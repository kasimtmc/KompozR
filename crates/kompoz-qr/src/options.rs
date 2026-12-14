//! What a QR code painter draws, as qrose's options give it (`io.github.alexzhirkevich.qrose.options`): the shapes
//! of its pixels, of its eyes' balls and frames and of the whole code, the brushes they are filled with, a logo in the
//! middle, a background, the error correction level; and KompozR's own quiet zone. Each kind of shape is a value
//! with a companion of its name (`QrPixelShape.circle()`, `QrBallShape.roundCorners(.25f)`), equal to another made the
//! same way; one of one's own is drawn by a function (`QrPixelShape::custom`), equal only to itself.

use kompoz_graphics::{
    Brush, Color, ColorFilter, CornerRadius, Density, ImageBitmap, ImageBitmapConfig, ImageShader, LayoutDirection,
    Matrix, Offset, Path, PathDirection, Rect, RectangleShape, RoundRect, ShaderBrush, Shape, Size, TileMode,
};
use kompoz_runtime::kt::Random;
use kompoz_runtime::named;
use kompoz_ui::draw::{Canvas, DrawScope, Painter};
use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

// ---- Neighbors -----------------------------------------------------------------------------------------------------

/// Which of the eight pixels around one are of its kind (qrose's `Neighbors`): what a pixel's shape may join to.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Neighbors {
    pub top_left: bool,
    pub top_right: bool,
    pub left: bool,
    pub top: bool,
    pub right: bool,
    pub bottom_left: bool,
    pub bottom: bool,
    pub bottom_right: bool,
}

/// qrose's `Neighbors(…)`: none of them by default.
///
/// Kotlin: `Neighbors(topLeft: Boolean = false, topRight: Boolean = false, left: Boolean = false, top: Boolean = false, right: Boolean = false, bottomLeft: Boolean = false, bottom: Boolean = false, bottomRight: Boolean = false)`
#[named(type)]
pub fn Neighbors(
    #[default(false)] top_left: bool,
    #[default(false)] top_right: bool,
    #[default(false)] left: bool,
    #[default(false)] top: bool,
    #[default(false)] right: bool,
    #[default(false)] bottom_left: bool,
    #[default(false)] bottom: bool,
    #[default(false)] bottom_right: bool,
) -> Neighbors {
    Neighbors { top_left, top_right, left, top, right, bottom_left, bottom, bottom_right }
}

impl Neighbors {
    /// None of them (qrose's `Neighbors.Empty`).
    pub const Empty: Neighbors = Neighbors {
        top_left: false,
        top_right: false,
        left: false,
        top: false,
        right: false,
        bottom_left: false,
        bottom: false,
        bottom_right: false,
    };

    /// Whether any of them is (qrose's `hasAny`).
    pub fn has_any(&self) -> bool {
        self.top_left
            || self.top_right
            || self.left
            || self.top
            || self.right
            || self.bottom_left
            || self.bottom
            || self.bottom_right
    }

    /// Whether the four beside it are (qrose's `hasAllNearest`).
    pub fn has_all_nearest(&self) -> bool {
        self.top && self.bottom && self.left && self.right
    }

    /// Whether all eight are (qrose's `hasAll`).
    pub fn has_all(&self) -> bool {
        self.has_all_nearest() && self.top_left && self.top_right && self.bottom_left && self.bottom_right
    }

    /// An eye's (the corners' finder patterns: 0 top left, 1 top right, 2 bottom left, 3 bottom right): what lies
    /// towards the code's middle.
    pub(crate) fn for_eye(number: usize, four_eyed: bool) -> Neighbors {
        match number {
            0 => Neighbors { bottom: true, right: true, bottom_right: four_eyed, ..Neighbors::Empty },
            1 => Neighbors { bottom: four_eyed, left: true, bottom_left: true, ..Neighbors::Empty },
            2 => Neighbors { top: true, top_right: true, right: four_eyed, ..Neighbors::Empty },
            _ => Neighbors { top: true, left: true, top_left: true, ..Neighbors::Empty },
        }
    }
}

// ---- The code's matrix ---------------------------------------------------------------------------------------------

/// What a cell of a [`QrCodeMatrix`] is (qrose's `QrCodeMatrix.PixelType`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PixelType {
    DarkPixel,
    LightPixel,
    /// Nothing drawn.
    Background,
    /// Under the logo (nothing drawn).
    Logo,
}

/// A square of cells, `[x, y]` (qrose's `QrCodeMatrix`): the code's, as a [`QrCodeShape`] changes it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct QrCodeMatrix {
    size: usize,
    types: Vec<PixelType>,
}

impl QrCodeMatrix {
    /// `size` × `size` cells of `fill`.
    pub fn new(size: usize, fill: PixelType) -> QrCodeMatrix {
        QrCodeMatrix { size, types: vec![fill; size * size] }
    }

    /// The code's modules: dark ones dark, the others light.
    pub fn of_code(code: &crate::QrCode) -> QrCodeMatrix {
        let size = code.size();
        let mut m = QrCodeMatrix::new(size, PixelType::LightPixel);
        for y in 0..size {
            for x in 0..size {
                if code.get(x, y) {
                    m.set(x, y, PixelType::DarkPixel);
                }
            }
        }
        m
    }

    /// Its side, cells.
    pub fn size(&self) -> usize {
        self.size
    }

    /// The cell at `x`, `y`. Panics outside it (qrose throws).
    #[track_caller]
    pub fn get(&self, x: usize, y: usize) -> PixelType {
        assert!(x < self.size && y < self.size, "kompoz: ({x}, {y}) is outside a QR matrix of {}", self.size);
        self.types[x + y * self.size]
    }

    /// Sets the cell at `x`, `y`. Panics outside it.
    #[track_caller]
    pub fn set(&mut self, x: usize, y: usize, kind: PixelType) {
        assert!(x < self.size && y < self.size, "kompoz: ({x}, {y}) is outside a QR matrix of {}", self.size);
        self.types[x + y * self.size] = kind;
    }

    /// Which cells around `x`, `y` are of its kind (outside: none).
    pub fn neighbors(&self, x: usize, y: usize) -> Neighbors {
        let (x, y) = (x as isize, y as isize);
        let me = self.get(x as usize, y as usize);
        let same = |i: isize, j: isize| {
            i >= 0
                && j >= 0
                && (i as usize) < self.size
                && (j as usize) < self.size
                && self.get(i as usize, j as usize) == me
        };
        Neighbors {
            top_left: same(x - 1, y - 1),
            top_right: same(x + 1, y - 1),
            left: same(x - 1, y),
            top: same(x, y - 1),
            right: same(x + 1, y),
            bottom_left: same(x - 1, y + 1),
            bottom: same(x, y + 1),
            bottom_right: same(x + 1, y + 1),
        }
    }

    /// The matrix `margin` cells wider on each side, the margin `fill`.
    pub(crate) fn padded(&self, margin: usize, fill: PixelType) -> QrCodeMatrix {
        let mut m = QrCodeMatrix::new(self.size + 2 * margin, fill);
        for y in 0..self.size {
            for x in 0..self.size {
                m.set(x + margin, y + margin, self.get(x, y));
            }
        }
        m
    }
}

// ---- Shapes --------------------------------------------------------------------------------------------------------

/// A shape's path in `size` from what is around it (qrose's `QrShapeModifier.path`).
pub type ShapeFunction = Rc<dyn Fn(f32, Neighbors) -> Path>;

/// The shapes qrose has (each a class of its own there), and one's own.
#[derive(Clone)]
pub(crate) enum ShapeKind {
    Square(f32),
    Circle(f32),
    /// Corners: top left, bottom left, top right, bottom right.
    RoundCorners {
        radius: f32,
        with_neighbors: bool,
        corners: [bool; 4],
    },
    VerticalLines(f32),
    HorizontalLines(f32),
    Rectangle {
        size: f32,
        aspect_ratio: f32,
        corner_radius: f32,
    },
    Oval {
        size: f32,
        aspect_ratio: f32,
    },
    SquareFrame(f32),
    CircleFrame(f32),
    RoundCornersFrame {
        corner: f32,
        width: f32,
        corners: [bool; 4],
    },
    /// A ball of 3 × 3 pixels of this shape.
    BallOfPixels(Rc<ShapeKind>),
    /// A frame of 7 × 7 pixels' ring of this shape.
    FrameOfPixels(Rc<ShapeKind>),
    Custom(ShapeFunction),
}

impl PartialEq for ShapeKind {
    fn eq(&self, o: &ShapeKind) -> bool {
        use ShapeKind::*;
        match (self, o) {
            (Square(a), Square(b))
            | (Circle(a), Circle(b))
            | (VerticalLines(a), VerticalLines(b))
            | (HorizontalLines(a), HorizontalLines(b))
            | (SquareFrame(a), SquareFrame(b))
            | (CircleFrame(a), CircleFrame(b)) => a == b,
            (
                RoundCorners { radius: a, with_neighbors: n, corners: c },
                RoundCorners { radius: b, with_neighbors: m, corners: d },
            ) => a == b && n == m && c == d,
            (
                Rectangle { size: a, aspect_ratio: r, corner_radius: c },
                Rectangle { size: b, aspect_ratio: s, corner_radius: d },
            ) => a == b && r == s && c == d,
            (Oval { size: a, aspect_ratio: r }, Oval { size: b, aspect_ratio: s }) => a == b && r == s,
            (
                RoundCornersFrame { corner: a, width: w, corners: c },
                RoundCornersFrame { corner: b, width: v, corners: d },
            ) => a == b && w == v && c == d,
            (BallOfPixels(a), BallOfPixels(b)) | (FrameOfPixels(a), FrameOfPixels(b)) => a == b,
            (Custom(a), Custom(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl fmt::Debug for ShapeKind {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        use ShapeKind::*;
        match self {
            Square(s) => write!(f, "square({s})"),
            Circle(s) => write!(f, "circle({s})"),
            RoundCorners { radius, .. } => write!(f, "roundCorners({radius})"),
            VerticalLines(w) => write!(f, "verticalLines({w})"),
            HorizontalLines(w) => write!(f, "horizontalLines({w})"),
            Rectangle { aspect_ratio, corner_radius, .. } => write!(f, "rect({aspect_ratio}, {corner_radius})"),
            Oval { aspect_ratio, .. } => write!(f, "oval({aspect_ratio})"),
            SquareFrame(s) => write!(f, "square({s})"),
            CircleFrame(s) => write!(f, "circle({s})"),
            RoundCornersFrame { corner, width, .. } => write!(f, "roundCorners({corner}, {width})"),
            BallOfPixels(p) | FrameOfPixels(p) => write!(f, "asPixel({p:?})"),
            Custom(_) => f.write_str("custom"),
        }
    }
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(x, y, x + w, y + h)
}

fn corner_radii(r: CornerRadius, corners: [bool; 4], allowed: [bool; 4]) -> [CornerRadius; 4] {
    let at = |i: usize| if corners[i] && allowed[i] { r } else { CornerRadius::Zero };
    // top left, top right, bottom right, bottom left
    [at(0), at(2), at(3), at(1)]
}

impl ShapeKind {
    /// Its path in a square of `size` (from its top left).
    pub(crate) fn path(&self, size: f32, n: Neighbors) -> Path {
        let mut p = Path::new();
        let dir = PathDirection::CounterClockwise;
        match self {
            ShapeKind::Square(s) => {
                let s2 = size * s.clamp(0.0, 1.0);
                let o = (size - s2) / 2.0;
                p.add_rect(rect(o, o, s2, s2), dir);
            }
            ShapeKind::Circle(s) => {
                let s2 = size * s.clamp(0.0, 1.0);
                let o = (size - s2) / 2.0;
                p.add_oval(rect(o, o, s2, s2), dir);
            }
            ShapeKind::RoundCorners { radius, with_neighbors, corners } => {
                let c = radius.clamp(0.0, 0.5) * size;
                let wn = *with_neighbors;
                let allowed = [
                    !wn || !n.top && !n.left,
                    !wn || !n.bottom && !n.left,
                    !wn || !n.top && !n.right,
                    !wn || !n.bottom && !n.right,
                ];
                let [tl, tr, br, bl] = corner_radii(CornerRadius::new(c, c), *corners, allowed);
                p.add_round_rect(&RoundRect::from_rect(rect(0.0, 0.0, size, size), tl, tr, br, bl), dir);
            }
            ShapeKind::VerticalLines(w) => {
                let pad = size * (1.0 - w.clamp(0.0, 1.0));
                let width = size - pad * 2.0;
                if n.top {
                    p.add_rect(rect(pad, 0.0, width, size / 2.0), dir);
                } else {
                    p.add_arc(rect(pad, 0.0, width, size), 180.0, 180.0);
                }
                if n.bottom {
                    p.add_rect(rect(pad, size / 2.0, width, size / 2.0), dir);
                } else {
                    p.add_arc(rect(pad, 0.0, width, size), 0.0, 180.0);
                }
            }
            ShapeKind::HorizontalLines(w) => {
                let pad = size * (1.0 - w.clamp(0.0, 1.0));
                let height = size - pad * 2.0;
                if n.left {
                    p.add_rect(rect(0.0, pad, size / 2.0, height), dir);
                } else {
                    p.add_arc(rect(0.0, pad, size, height), 90.0, 180.0);
                }
                if n.right {
                    p.add_rect(rect(size / 2.0, pad, size / 2.0, height), dir);
                } else {
                    p.add_arc(rect(0.0, pad, size, height), -90.0, 180.0);
                }
            }
            ShapeKind::Rectangle { size: s, aspect_ratio, corner_radius } => {
                let s2 = size * s.clamp(0.0, 1.0);
                let r = within(size, s2, *aspect_ratio);
                if *corner_radius == 0.0 {
                    p.add_rect(r, dir);
                } else {
                    let c = corner_radius.clamp(0.0, 0.5) * size;
                    p.add_round_rect(&RoundRect::from_rect_radius(r, CornerRadius::new(c, c)), dir);
                }
            }
            ShapeKind::Oval { size: s, aspect_ratio } => {
                let s2 = size * s.clamp(0.0, 1.0);
                p.add_oval(within(size, s2, *aspect_ratio), dir);
            }
            ShapeKind::SquareFrame(s) => {
                let w = size / 7.0 * s.max(0.0);
                p.add_rect(rect(0.0, 0.0, size, size), dir);
                p.add_rect(Rect::new(w, w, size - w, size - w), dir);
            }
            ShapeKind::CircleFrame(s) => {
                let w = size / 7.0 * s.max(0.0);
                p.add_oval(rect(0.0, 0.0, size, size), dir);
                p.add_oval(Rect::new(w, w, size - w, size - w), dir);
            }
            ShapeKind::RoundCornersFrame { corner, width, corners } => {
                let w = size / 7.0 * width.max(0.0);
                let c = corner.clamp(0.0, 0.5);
                let (outer, inner) = (c * size, c * (size - 4.0 * w));
                let all = [true; 4];
                let [tl, tr, br, bl] = corner_radii(CornerRadius::new(outer, outer), *corners, all);
                p.add_round_rect(&RoundRect::from_rect(rect(0.0, 0.0, size, size), tl, tr, br, bl), dir);
                let [tl, tr, br, bl] = corner_radii(CornerRadius::new(inner, inner), *corners, all);
                p.add_round_rect(&RoundRect::from_rect(Rect::new(w, w, size - w, size - w), tl, tr, br, bl), dir);
            }
            ShapeKind::BallOfPixels(pixel) => {
                let m = QrCodeMatrix::new(3, PixelType::DarkPixel);
                for i in 0..3 {
                    for j in 0..3 {
                        let s = size / 3.0;
                        p.add_path(&pixel.path(s, m.neighbors(i, j)), Offset::new(s * i as f32, s * j as f32));
                    }
                }
            }
            ShapeKind::FrameOfPixels(pixel) => {
                let mut m = QrCodeMatrix::new(7, PixelType::Background);
                for i in 0..7 {
                    for j in 0..7 {
                        if i == 0 || j == 0 || i == 6 || j == 6 {
                            m.set(i, j, PixelType::DarkPixel);
                        }
                    }
                }
                let s = size / 7.0;
                for i in 0..7 {
                    for j in 0..7 {
                        if m.get(i, j) == PixelType::DarkPixel {
                            p.add_path(&pixel.path(s, m.neighbors(i, j)), Offset::new(s * i as f32, s * j as f32));
                        }
                    }
                }
            }
            ShapeKind::Custom(f) => p = f(size, n),
        }
        p
    }
}

/// A shape of side `s` of `aspect_ratio` centered in a square of `size` along its long side.
fn within(size: f32, s: f32, aspect_ratio: f32) -> Rect {
    if aspect_ratio > 1.0 {
        let (w, h) = (s, s / aspect_ratio);
        rect((size - w) / 2.0, 0.0, w, h)
    } else {
        let (w, h) = (s * aspect_ratio, s);
        rect(0.0, (size - h) / 2.0, w, h)
    }
}

macro_rules! shape_type {
    ($(#[$doc:meta])* $name:ident, $default:expr) => {
        $(#[$doc])*
        #[derive(Clone, PartialEq, Debug)]
        pub struct $name {
            pub(crate) kind: ShapeKind,
        }

        impl $name {
            /// Its default (qrose's `Default`).
            pub const Default: $name = $name { kind: $default };

            /// A shape of one's own: its path in a square of `size` from what is around it. Equal only to itself.
            pub fn custom(path: impl Fn(f32, Neighbors) -> Path + 'static) -> $name {
                $name { kind: ShapeKind::Custom(Rc::new(path)) }
            }

            /// Its path in a square of `size` (qrose's `QrShapeModifier.path`).
            pub fn path(&self, size: f32, neighbors: Neighbors) -> Path {
                self.kind.path(size, neighbors)
            }
        }

        impl Default for $name {
            fn default() -> $name {
                $name::Default
            }
        }

        /// The companion (Kotlin's type itself, as in `QrPixelShape.circle()`): its default.
        pub const $name: $name = $name::Default;
    };
}

shape_type!(
    /// The shape of a code's pixels (qrose's `QrPixelShape`), dark ones or light ones: in a pixel's square, from
    /// which pixels around it are of its kind.
    QrPixelShape,
    ShapeKind::Square(1.0)
);

shape_type!(
    /// The shape of an eye's ball (qrose's `QrBallShape`): in 3 × 3 pixels, drawn turned to each corner where the
    /// shapes are symmetric about the middle.
    QrBallShape,
    ShapeKind::Square(1.0)
);

shape_type!(
    /// The shape of an eye's frame (qrose's `QrFrameShape`): a ring in 7 × 7 pixels (filled even-odd).
    QrFrameShape,
    ShapeKind::SquareFrame(1.0)
);

shape_type!(
    /// The shape of the logo's place (qrose's `QrLogoShape`): what is cleared around it.
    QrLogoShape,
    ShapeKind::Rectangle { size: 1.0, aspect_ratio: 1.0, corner_radius: 0.0 }
);

#[named]
impl QrPixelShape {
    /// Squares `size` of a pixel wide (qrose's `QrPixelShape.square`).
    ///
    /// Kotlin: `QrPixelShape.square(size: Float = 1f): QrPixelShape`
    pub fn square(&self, #[default(1.0)] size: f32) -> QrPixelShape {
        QrPixelShape { kind: ShapeKind::Square(size) }
    }

    /// Circles `size` of a pixel wide (qrose's `QrPixelShape.circle`).
    ///
    /// Kotlin: `QrPixelShape.circle(size: Float = 1f): QrPixelShape`
    pub fn circle(&self, #[default(1.0)] size: f32) -> QrPixelShape {
        QrPixelShape { kind: ShapeKind::Circle(size) }
    }

    /// Squares whose corners are rounded by `radius` of a pixel where no neighbor joins them (qrose's
    /// `QrPixelShape.roundCorners`).
    ///
    /// Kotlin: `QrPixelShape.roundCorners(radius: Float = 0.5f): QrPixelShape`
    pub fn round_corners(&self, #[default(0.5)] radius: f32) -> QrPixelShape {
        QrPixelShape { kind: ShapeKind::RoundCorners { radius, with_neighbors: true, corners: [true; 4] } }
    }

    /// Vertical lines `width` of a pixel wide, joined up and down, round at their ends (qrose's
    /// `QrPixelShape.verticalLines`).
    ///
    /// Kotlin: `QrPixelShape.verticalLines(width: Float = 1f): QrPixelShape`
    pub fn vertical_lines(&self, #[default(1.0)] width: f32) -> QrPixelShape {
        QrPixelShape { kind: ShapeKind::VerticalLines(width) }
    }

    /// Horizontal lines `width` of a pixel high, joined left and right, round at their ends (qrose's
    /// `QrPixelShape.horizontalLines`).
    ///
    /// Kotlin: `QrPixelShape.horizontalLines(width: Float = 1f): QrPixelShape`
    pub fn horizontal_lines(&self, #[default(1.0)] width: f32) -> QrPixelShape {
        QrPixelShape { kind: ShapeKind::HorizontalLines(width) }
    }
}

#[named]
impl QrBallShape {
    /// A square `size` of the ball wide (qrose's `QrBallShape.square`).
    ///
    /// Kotlin: `QrBallShape.square(size: Float = 1f): QrBallShape`
    pub fn square(&self, #[default(1.0)] size: f32) -> QrBallShape {
        QrBallShape { kind: ShapeKind::Square(size) }
    }

    /// A circle `size` of the ball wide (qrose's `QrBallShape.circle`).
    ///
    /// Kotlin: `QrBallShape.circle(size: Float = 1f): QrBallShape`
    pub fn circle(&self, #[default(1.0)] size: f32) -> QrBallShape {
        QrBallShape { kind: ShapeKind::Circle(size) }
    }

    /// A square whose corners asked for are rounded by `radius` of it (qrose's `QrBallShape.roundCorners`).
    ///
    /// Kotlin: `QrBallShape.roundCorners(radius: Float, topLeft: Boolean = true, bottomLeft: Boolean = true, topRight: Boolean = true, bottomRight: Boolean = true): QrBallShape`
    pub fn round_corners(
        &self,
        radius: f32,
        #[default(true)] top_left: bool,
        #[default(true)] bottom_left: bool,
        #[default(true)] top_right: bool,
        #[default(true)] bottom_right: bool,
    ) -> QrBallShape {
        let corners = [top_left, bottom_left, top_right, bottom_right];
        QrBallShape { kind: ShapeKind::RoundCorners { radius, with_neighbors: false, corners } }
    }

    /// 3 × 3 pixels of `pixel_shape` (qrose's `QrBallShape.asPixel`).
    ///
    /// Kotlin: `QrBallShape.asPixel(pixelShape: QrPixelShape): QrBallShape`
    pub fn as_pixel(&self, pixel_shape: QrPixelShape) -> QrBallShape {
        QrBallShape { kind: ShapeKind::BallOfPixels(Rc::new(pixel_shape.kind)) }
    }
}

#[named]
impl QrFrameShape {
    /// A square ring `size` pixels wide (qrose's `QrFrameShape.square`).
    ///
    /// Kotlin: `QrFrameShape.square(size: Float = 1f): QrFrameShape`
    pub fn square(&self, #[default(1.0)] size: f32) -> QrFrameShape {
        QrFrameShape { kind: ShapeKind::SquareFrame(size) }
    }

    /// A round ring `size` pixels wide (qrose's `QrFrameShape.circle`).
    ///
    /// Kotlin: `QrFrameShape.circle(size: Float = 1f): QrFrameShape`
    pub fn circle(&self, #[default(1.0)] size: f32) -> QrFrameShape {
        QrFrameShape { kind: ShapeKind::CircleFrame(size) }
    }

    /// A square ring `width` pixels wide whose corners asked for are rounded by `corner` of it (qrose's
    /// `QrFrameShape.roundCorners`).
    ///
    /// Kotlin: `QrFrameShape.roundCorners(corner: Float, width: Float = 1f, topLeft: Boolean = true, bottomLeft: Boolean = true, topRight: Boolean = true, bottomRight: Boolean = true): QrFrameShape`
    pub fn round_corners(
        &self,
        corner: f32,
        #[default(1.0)] width: f32,
        #[default(true)] top_left: bool,
        #[default(true)] bottom_left: bool,
        #[default(true)] top_right: bool,
        #[default(true)] bottom_right: bool,
    ) -> QrFrameShape {
        let corners = [top_left, bottom_left, top_right, bottom_right];
        QrFrameShape { kind: ShapeKind::RoundCornersFrame { corner, width, corners } }
    }

    /// The ring of 7 × 7 pixels of `pixel_shape` (qrose's `QrFrameShape.asPixel`).
    ///
    /// Kotlin: `QrFrameShape.asPixel(pixelShape: QrPixelShape): QrFrameShape`
    pub fn as_pixel(&self, pixel_shape: QrPixelShape) -> QrFrameShape {
        QrFrameShape { kind: ShapeKind::FrameOfPixels(Rc::new(pixel_shape.kind)) }
    }
}

#[named]
impl QrLogoShape {
    /// A circle (qrose's `QrLogoShape.circle`).
    ///
    /// Kotlin: `QrLogoShape.circle(): QrLogoShape`
    pub fn circle(&self) -> QrLogoShape {
        QrLogoShape { kind: ShapeKind::Circle(1.0) }
    }

    /// A rectangle of `aspect_ratio`, its corners rounded by `corner_radius` of it (qrose's `QrLogoShape.rect`).
    ///
    /// Kotlin: `QrLogoShape.rect(aspectRatio: Float, cornerRadius: Float = 0f): QrLogoShape`
    pub fn rect(&self, aspect_ratio: f32, #[default(0.0)] corner_radius: f32) -> QrLogoShape {
        QrLogoShape { kind: ShapeKind::Rectangle { size: 1.0, aspect_ratio, corner_radius } }
    }

    /// An oval of `aspect_ratio` (qrose's `QrLogoShape.oval`).
    ///
    /// Kotlin: `QrLogoShape.oval(aspectRatio: Float): QrLogoShape`
    pub fn oval(&self, aspect_ratio: f32) -> QrLogoShape {
        QrLogoShape { kind: ShapeKind::Oval { size: 1.0, aspect_ratio } }
    }

    /// A square whose corners are rounded by `radius` of it (qrose's `QrLogoShape.roundCorners`).
    ///
    /// Kotlin: `QrLogoShape.roundCorners(radius: Float): QrLogoShape`
    pub fn round_corners(&self, radius: f32) -> QrLogoShape {
        QrLogoShape { kind: ShapeKind::RoundCorners { radius, with_neighbors: false, corners: [true; 4] } }
    }
}

// ---- The code's shape ----------------------------------------------------------------------------------------------

#[derive(Clone)]
enum CodeKind {
    Square,
    Circle { padding: f32, precise: bool, seed: i32 },
    Hexagon { rotation: f32, precise: bool, seed: i32 },
    Custom { size_increase: f32, transform: Rc<dyn Fn(&QrCodeMatrix) -> QrCodeMatrix> },
}

/// The shape of the whole code (qrose's `QrCodeShape`): the square, or the code inside a circle or a hexagon of
/// random pixels that readers ignore.
#[derive(Clone)]
pub struct QrCodeShape {
    kind: CodeKind,
}

impl PartialEq for QrCodeShape {
    fn eq(&self, o: &QrCodeShape) -> bool {
        match (&self.kind, &o.kind) {
            (CodeKind::Square, CodeKind::Square) => true,
            (
                CodeKind::Circle { padding: a, precise: p, seed: s },
                CodeKind::Circle { padding: b, precise: q, seed: t },
            ) => a == b && p == q && s == t,
            (
                CodeKind::Hexagon { rotation: a, precise: p, seed: s },
                CodeKind::Hexagon { rotation: b, precise: q, seed: t },
            ) => a == b && p == q && s == t,
            (CodeKind::Custom { transform: a, .. }, CodeKind::Custom { transform: b, .. }) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl fmt::Debug for QrCodeShape {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match &self.kind {
            CodeKind::Square => f.write_str("QrCodeShape.Default"),
            CodeKind::Circle { padding, .. } => write!(f, "QrCodeShape.circle({padding})"),
            CodeKind::Hexagon { rotation, .. } => write!(f, "QrCodeShape.hexagon({rotation})"),
            CodeKind::Custom { .. } => f.write_str("QrCodeShape.custom"),
        }
    }
}

impl QrCodeShape {
    /// The square (qrose's `QrCodeShape.Default`).
    pub const Default: QrCodeShape = QrCodeShape { kind: CodeKind::Square };

    /// A shape of one's own: the code's matrix made into another, the code in it, `size_increase` times as large.
    pub fn custom(size_increase: f32, transform: impl Fn(&QrCodeMatrix) -> QrCodeMatrix + 'static) -> QrCodeShape {
        QrCodeShape { kind: CodeKind::Custom { size_increase, transform: Rc::new(transform) } }
    }

    /// How many times as large as the code it is (qrose's `shapeSizeIncrease`).
    pub fn shape_size_increase(&self) -> f32 {
        match &self.kind {
            CodeKind::Square => 1.0,
            CodeKind::Circle { padding, .. } => 1.0 + (*padding as f64 * std::f64::consts::SQRT_2 - 1.0) as f32,
            CodeKind::Hexagon { .. } => 1.6,
            CodeKind::Custom { size_increase, .. } => *size_increase,
        }
    }

    /// The code's matrix in this shape (qrose's `QrCodeMatrix.transform`).
    pub fn transform(&self, m: &QrCodeMatrix) -> QrCodeMatrix {
        match &self.kind {
            CodeKind::Square => m.clone(),
            CodeKind::Circle { padding, precise, seed } => circle(m, *padding, *precise, &Random(*seed)),
            CodeKind::Hexagon { rotation, precise, seed } => hexagon(m, *rotation, *precise, &Random(*seed)),
            CodeKind::Custom { transform, .. } => transform(m),
        }
    }
}

impl Default for QrCodeShape {
    fn default() -> QrCodeShape {
        QrCodeShape::Default
    }
}

/// The companion (Kotlin's `QrCodeShape`, as in `QrCodeShape.circle()`): the square.
pub const QrCodeShape: QrCodeShape = QrCodeShape::Default;

/// Kotlin's `Random.nextBoolean()`.
fn next_boolean(r: &Random) -> bool {
    r.next_bits(1) != 0
}

/// Kotlin's `Random.nextFloat()`.
pub(crate) fn next_float(r: &Random) -> f32 {
    r.next_bits(24) as f32 / (1 << 24) as f32
}

#[named]
impl QrCodeShape {
    /// The code in a circle `padding` times its diagonal, of random pixels (qrose's `QrCodeShape.circle`): `precise`,
    /// the circle's edge whole. The random's next number seeds the pixels, so equal randoms make equal shapes.
    ///
    /// Kotlin: `QrCodeShape.circle(padding: Float = 1.1f, precise: Boolean = true, random: Random = Random(233)): QrCodeShape`
    pub fn circle(
        &self,
        #[default(1.1)] padding: f32,
        #[default(true)] precise: bool,
        #[default(Random(233))] random: Random,
    ) -> QrCodeShape {
        QrCodeShape { kind: CodeKind::Circle { padding, precise, seed: random.next_int() } }
    }

    /// The code in a hexagon turned `rotation` degrees, of random pixels (qrose's `QrCodeShape.hexagon`).
    ///
    /// Kotlin: `QrCodeShape.hexagon(rotation: Float = 30f, precise: Boolean = true, random: Random = Random(233)): QrCodeShape`
    pub fn hexagon(
        &self,
        #[default(30.0)] rotation: f32,
        #[default(true)] precise: bool,
        #[default(Random(233))] random: Random,
    ) -> QrCodeShape {
        QrCodeShape { kind: CodeKind::Hexagon { rotation, precise, seed: random.next_int() } }
    }
}

fn circle(m: &QrCodeMatrix, padding: f32, precise: bool, random: &Random) -> QrCodeMatrix {
    let size = m.size() as f64;
    let padding = padding.clamp(1.0, 2.0) as f64;
    let added = (((size * padding * std::f64::consts::SQRT_2) - size) / 2.0).round() as usize;
    let new_size = m.size() + 2 * added;
    let mut out = QrCodeMatrix::new(new_size, PixelType::Background);
    let center = new_size as f32 / 2.0;
    let in_circle = |i: f32, j: f32, r: f32| ((center - i).powi(2) + (center - j).powi(2)).sqrt() < r;
    for i in 0..new_size {
        for j in 0..new_size {
            let outside = i < added || j < added || i >= added + m.size() || j >= added + m.size();
            if outside && in_circle(i as f32, j as f32, center) {
                let in_small = !precise || in_circle(i as f32, j as f32, center - 1.0);
                let dark = !in_small || next_boolean(random);
                out.set(i, j, if dark { PixelType::DarkPixel } else { PixelType::LightPixel });
            }
        }
    }
    for i in 0..m.size() {
        for j in 0..m.size() {
            out.set(added + i, added + j, m.get(i, j));
        }
    }
    out
}

fn hexagon(m: &QrCodeMatrix, rotation: f32, precise: bool, random: &Random) -> QrCodeMatrix {
    let size = m.size() as f64;
    let a = (size * size / 1.268 / 1.268).sqrt();
    let new_size = (1.575 * size as f32) as usize;
    let mut out = QrCodeMatrix::new(new_size, PixelType::Background);
    let rad = rotation as f64 * 0.0174533;
    let (si, co) = (rad.sin(), rad.cos());
    let modulo60 = (rotation.round() as i32) % 60 == 0;
    let rotate = |x: usize, y: usize| -> (f64, f64) {
        let (x, y) = (x as f64, y as f64);
        if modulo60 { (x, y) } else { (x * co - y * si, x * si + y * co) }
    };
    let inside = |x1: f64, y1: f64, x2: f64, y2: f64, z: f64| -> bool {
        let (x, y) = ((x1 - x2).abs(), (y1 - y2).abs());
        let py1 = z * 0.86602540378;
        let px2 = z * 0.5088190451;
        let py2 = z * 0.8592582628;
        let a01 = -x * (py1 - y) - x * y;
        let a20 = -y * (px2 - x) + x * (py2 - y);
        let a03 = y * z;
        let a12 = -x * (py2 - y) - (px2 - x) * (py1 - y);
        let a32 = (z - x) * (py2 - y) + y * (px2 - x);
        (a01 * a12 >= 0.0 && a12 * a20 >= 0.0) || (a03 * a32 >= 0.0 && a32 * a20 >= 0.0)
    };
    let (cx, cy) = rotate(new_size / 2, new_size / 2);
    for i in 0..new_size {
        for j in 0..new_size {
            let (x, y) = rotate(i, j);
            if inside(x, y, cx, cy, a) {
                let in_small = !precise || inside(x, y, cx, cy, a - 1.1);
                let dark = !in_small || next_boolean(random);
                out.set(i, j, if dark { PixelType::DarkPixel } else { PixelType::LightPixel });
            }
        }
    }
    let diff = (new_size - m.size()) / 2;
    for i in 0..m.size() {
        for j in 0..m.size() {
            out.set(diff + i, diff + j, m.get(i, j));
        }
    }
    out
}

// ---- Brushes -------------------------------------------------------------------------------------------------------

/// Whether a brush paints the code as one (`Join`: its brush the code's size) or each pixel by itself (`Separate`:
/// its brush a pixel's, from its neighbors) (qrose's `QrBrushMode`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum QrBrushMode {
    #[default]
    Join,
    Separate,
}

#[derive(Clone)]
enum BrushKind {
    Solid(Color),
    Builder(Rc<dyn Fn(f32) -> Brush>),
    Random {
        probabilities: Vec<(f32, Color)>,
        seed: i32,
        random: Rc<RefCell<Random>>,
    },
    Image {
        painter: Rc<dyn Painter>,
        alpha: f32,
        color_filter: Option<ColorFilter>,
        kept: Rc<RefCell<Option<(i32, Brush)>>>,
    },
}

/// What a part of the code is filled with (qrose's `QrBrush`): a color, a brush of the code's size, a random color
/// a pixel, a painter's picture.
#[derive(Clone)]
pub struct QrBrush {
    mode: QrBrushMode,
    kind: BrushKind,
}

impl PartialEq for QrBrush {
    fn eq(&self, o: &QrBrush) -> bool {
        self.mode == o.mode
            && match (&self.kind, &o.kind) {
                (BrushKind::Solid(a), BrushKind::Solid(b)) => a == b,
                (BrushKind::Builder(a), BrushKind::Builder(b)) => Rc::ptr_eq(a, b),
                (
                    BrushKind::Random { probabilities: a, seed: s, .. },
                    BrushKind::Random { probabilities: b, seed: t, .. },
                ) => a == b && s == t,
                (
                    BrushKind::Image { painter: a, alpha: x, color_filter: f, .. },
                    BrushKind::Image { painter: b, alpha: y, color_filter: g, .. },
                ) => **a == **b && x == y && f == g,
                _ => false,
            }
    }
}

impl fmt::Debug for QrBrush {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match &self.kind {
            BrushKind::Solid(c) => write!(f, "QrBrush.solid({c:?})"),
            BrushKind::Builder(_) => write!(f, "QrBrush.brush({:?})", self.mode),
            BrushKind::Random { probabilities, .. } => write!(f, "QrBrush.random({probabilities:?})"),
            BrushKind::Image { .. } => f.write_str("QrBrush.image"),
        }
    }
}

impl QrBrush {
    /// Black (qrose's `QrBrush.Default`).
    pub const Default: QrBrush = QrBrush { mode: QrBrushMode::Join, kind: BrushKind::Solid(Color::Black) };
    /// None: the part isn't drawn, or (an eye's) is the dark pixels' (qrose's `QrBrush.Unspecified`).
    pub const Unspecified: QrBrush = QrBrush { mode: QrBrushMode::Join, kind: BrushKind::Solid(Color::Unspecified) };

    /// How it paints.
    pub fn mode(&self) -> QrBrushMode {
        self.mode
    }

    /// Whether it is none (qrose's `isUnspecified`).
    pub fn is_unspecified(&self) -> bool {
        matches!(self.kind, BrushKind::Solid(c) if c == Color::Unspecified)
    }

    /// Whether it is some (qrose's `isSpecified`).
    pub fn is_specified(&self) -> bool {
        !self.is_unspecified()
    }

    /// The brush for a part `size` wide whose neighbors are `neighbors` (qrose's `QrBrush.brush(size, neighbors)`).
    pub fn brush_of(&self, size: f32, neighbors: Neighbors) -> Brush {
        let _ = neighbors;
        match &self.kind {
            BrushKind::Solid(c) => (*c).into(),
            BrushKind::Builder(b) => b(size),
            BrushKind::Random { probabilities, random, .. } => {
                let total: f32 = probabilities.iter().map(|p| p.0).sum();
                let mut at = next_float(&random.borrow()) * total;
                for (p, c) in probabilities {
                    if at <= *p {
                        return (*c).into();
                    }
                    at -= p;
                }
                probabilities.last().map_or(Color::Unspecified, |p| p.1).into()
            }
            BrushKind::Image { painter, alpha, color_filter, kept } => {
                let side = size as i32;
                if let Some((s, b)) = &*kept.borrow()
                    && *s == side
                {
                    return b.clone();
                }
                let Some(image) = picture_of(&**painter, side, *alpha, color_filter.as_ref()) else {
                    return Color::Unspecified.into();
                };
                let brush = ShaderBrush(ImageShader(image, TileMode::Decal, TileMode::Decal));
                *kept.borrow_mut() = Some((side, brush.clone()));
                brush
            }
        }
    }

    /// Starts its random colors again (each drawing of a code the same).
    pub(crate) fn restart(&self) {
        if let BrushKind::Random { seed, random, .. } = &self.kind {
            *random.borrow_mut() = Random(*seed);
        }
    }
}

impl Default for QrBrush {
    fn default() -> QrBrush {
        QrBrush::Default
    }
}

/// The companion (Kotlin's `QrBrush`, as in `QrBrush.solid(Color.Red)`): black.
pub const QrBrush: QrBrush = QrBrush::Default;

/// `painter` drawn into a `side` × `side` picture.
fn picture_of(painter: &dyn Painter, side: i32, alpha: f32, color_filter: Option<&ColorFilter>) -> Option<ImageBitmap> {
    if side <= 0 || !ImageBitmap::size_ok(side, side) {
        return None;
    }
    let image = ImageBitmap::new(
        side,
        side,
        ImageBitmapConfig::Argb8888,
        true,
        &kompoz_graphics::colorspace::ColorSpaces::Srgb,
    );
    {
        let mut canvas = Canvas::from_image(&image);
        let size = Size::new(side as f32, side as f32);
        let mut scope = DrawScope::over_canvas(&mut canvas, size, LayoutDirection::Ltr, Density::new(1.0, 1.0));
        painter.draw(&mut scope, size, alpha, color_filter);
    }
    Some(image)
}

#[named]
impl QrBrush {
    /// One color (qrose's `QrBrush.solid`).
    ///
    /// Kotlin: `QrBrush.solid(color: Color): QrBrush`
    pub fn solid(&self, color: Color) -> QrBrush {
        QrBrush { mode: QrBrushMode::Join, kind: BrushKind::Solid(color) }
    }

    /// A brush made for the size it paints (the code's, joined; a pixel's, separate) (qrose's `QrBrush.brush`).
    /// Equal only to itself.
    ///
    /// Kotlin: `QrBrush.brush(mode: QrBrushMode = QrBrushMode.Join, builder: (Float) -> Brush): QrBrush`
    pub fn brush(
        &self,
        #[default(QrBrushMode::Join)] mode: QrBrushMode,
        builder: impl Fn(f32) -> Brush + 'static,
    ) -> QrBrush {
        QrBrush { mode, kind: BrushKind::Builder(Rc::new(builder)) }
    }

    /// A color a pixel, each of `probabilities`' colors as likely as its share (qrose's `QrBrush.random`); the
    /// random's next number seeds them, so equal randoms paint alike. Panics with none (qrose throws).
    ///
    /// Kotlin: `QrBrush.random(vararg probabilities: Pair<Float, Color>, random: Random = Random(13)): QrBrush`
    #[track_caller]
    pub fn random(&self, probabilities: Vec<(f32, Color)>, #[default(Random(13))] random: Random) -> QrBrush {
        assert!(!probabilities.is_empty(), "kompoz: Random color list can't be empty");
        let seed = random.next_int();
        QrBrush {
            mode: QrBrushMode::Separate,
            kind: BrushKind::Random { probabilities, seed, random: Rc::new(RefCell::new(Random(seed))) },
        }
    }

    /// `painter`'s picture over the code (qrose's `QrBrush.image`), faded by `alpha`, through `color_filter`.
    ///
    /// Kotlin: `QrBrush.image(painter: Painter, alpha: Float = 1f, colorFilter: ColorFilter? = null): QrBrush`
    pub fn image(
        &self,
        painter: Rc<dyn Painter>,
        #[default(1.0)] alpha: f32,
        #[default(None)] color_filter: Option<ColorFilter>,
    ) -> QrBrush {
        let kept = Rc::new(RefCell::new(None));
        QrBrush { mode: QrBrushMode::Join, kind: BrushKind::Image { painter, alpha, color_filter, kept } }
    }
}

// ---- Logo padding --------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
enum PaddingKind {
    Empty,
    Accurate(f32),
    Natural(f32),
}

/// The room around the logo (qrose's sealed `QrLogoPadding`): none (`Empty`); the logo's shape cleared exactly
/// (`Accurate(size)`, `size` of the logo more); or the pixels it touches left out (`Natural(size)`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct QrLogoPadding {
    kind: PaddingKind,
}

impl QrLogoPadding {
    /// None (qrose's `QrLogoPadding.Empty`).
    pub const Empty: QrLogoPadding = QrLogoPadding { kind: PaddingKind::Empty };

    /// How much more than the logo it is (qrose's `size`).
    pub fn size(&self) -> f32 {
        match self.kind {
            PaddingKind::Empty => 0.0,
            PaddingKind::Accurate(s) | PaddingKind::Natural(s) => s,
        }
    }

    pub(crate) fn is_accurate(&self) -> bool {
        matches!(self.kind, PaddingKind::Accurate(_))
    }

    pub(crate) fn is_natural(&self) -> bool {
        matches!(self.kind, PaddingKind::Natural(_))
    }
}

impl Default for QrLogoPadding {
    fn default() -> QrLogoPadding {
        QrLogoPadding::Empty
    }
}

/// The companion (Kotlin's `QrLogoPadding`, as in `QrLogoPadding.Natural(.1f)`): none.
pub const QrLogoPadding: QrLogoPadding = QrLogoPadding::Empty;

#[named]
impl QrLogoPadding {
    /// The logo's shape `size` of it larger, cleared exactly (qrose's `QrLogoPadding.Accurate`).
    ///
    /// Kotlin: `QrLogoPadding.Accurate(size: Float): QrLogoPadding`
    pub fn Accurate(&self, size: f32) -> QrLogoPadding {
        QrLogoPadding { kind: PaddingKind::Accurate(size) }
    }

    /// The pixels the logo's shape `size` of it larger touches left out (qrose's `QrLogoPadding.Natural`).
    ///
    /// Kotlin: `QrLogoPadding.Natural(size: Float): QrLogoPadding`
    pub fn Natural(&self, size: f32) -> QrLogoPadding {
        QrLogoPadding { kind: PaddingKind::Natural(size) }
    }
}

// ---- Error correction ----------------------------------------------------------------------------------------------

/// How much of the code may be lost and still be read (qrose's `QrErrorCorrectionLevel`): `Auto` chooses by the
/// logo (Low without one, more the larger it is).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum QrErrorCorrectionLevel {
    #[default]
    Auto,
    Low,
    Medium,
    MediumHigh,
    High,
}

impl QrErrorCorrectionLevel {
    /// The encoder's level.
    pub fn error_correction(self) -> crate::QrErrorCorrection {
        use crate::QrErrorCorrection as E;
        match self {
            QrErrorCorrectionLevel::Auto | QrErrorCorrectionLevel::Low => E::L,
            QrErrorCorrectionLevel::Medium => E::M,
            QrErrorCorrectionLevel::MediumHigh => E::Q,
            QrErrorCorrectionLevel::High => E::H,
        }
    }

    /// `Auto`'s level for `options` (qrose's `fit`): High for four eyes (KompozR's); Low without a logo; High for a long logo or one over 0.3 of the
    /// code with its padding; MediumHigh from 0.2; Medium past 0.05. Another level is itself.
    pub fn fit(self, options: &QrOptions) -> QrErrorCorrectionLevel {
        if self != QrErrorCorrectionLevel::Auto {
            return self;
        }
        // (KompozR's: a fourth eye covers data, which only High recovers)
        if options.four_eyed {
            return QrErrorCorrectionLevel::High;
        }
        let logo = &options.logo;
        let Some(painter) = &logo.painter else { return QrErrorCorrectionLevel::Low };
        let size = logo.size * (1.0 + logo.padding.size());
        let s = painter.intrinsic_size();
        let ratio =
            if s.is_specified() && s.min_dimension() > 0.0 { s.max_dimension() / s.min_dimension() } else { 0.0 };
        if ratio.is_finite() && ratio > 1.25 || size > 0.3 {
            QrErrorCorrectionLevel::High
        } else if size >= 0.2 {
            QrErrorCorrectionLevel::MediumHigh
        } else if size > 0.05 {
            QrErrorCorrectionLevel::Medium
        } else {
            QrErrorCorrectionLevel::Low
        }
    }
}

// ---- The options ---------------------------------------------------------------------------------------------------

/// The shapes of a code (qrose's `QrShapes`): `central_symmetry` turns each eye to its corner.
#[derive(Clone, PartialEq, Debug)]
pub struct QrShapes {
    pub code: QrCodeShape,
    pub dark_pixel: QrPixelShape,
    pub light_pixel: QrPixelShape,
    pub ball: QrBallShape,
    pub frame: QrFrameShape,
    pub central_symmetry: bool,
}

/// qrose's `QrShapes(…)`.
///
/// Kotlin: `QrShapes(code: QrCodeShape = QrCodeShape.Default, darkPixel: QrPixelShape = QrPixelShape.Default, lightPixel: QrPixelShape = QrPixelShape.Default, ball: QrBallShape = QrBallShape.Default, frame: QrFrameShape = QrFrameShape.Default, centralSymmetry: Boolean = true)`
#[named(type)]
pub fn QrShapes(
    #[default(QrCodeShape::Default)] code: QrCodeShape,
    #[default(QrPixelShape::Default)] dark_pixel: QrPixelShape,
    #[default(QrPixelShape::Default)] light_pixel: QrPixelShape,
    #[default(QrBallShape::Default)] ball: QrBallShape,
    #[default(QrFrameShape::Default)] frame: QrFrameShape,
    #[default(true)] central_symmetry: bool,
) -> QrShapes {
    QrShapes { code, dark_pixel, light_pixel, ball, frame, central_symmetry }
}

impl Default for QrShapes {
    fn default() -> QrShapes {
        QrShapes {
            code: QrCodeShape::Default,
            dark_pixel: QrPixelShape::Default,
            light_pixel: QrPixelShape::Default,
            ball: QrBallShape::Default,
            frame: QrFrameShape::Default,
            central_symmetry: true,
        }
    }
}

/// The brushes of a code (qrose's `QrColors`): its dark pixels (black), its light ones (none), its eyes' balls and
/// frames (the dark pixels').
#[derive(Clone, PartialEq, Debug)]
pub struct QrColors {
    pub dark: QrBrush,
    pub light: QrBrush,
    pub ball: QrBrush,
    pub frame: QrBrush,
}

/// qrose's `QrColors(…)`.
///
/// Kotlin: `QrColors(dark: QrBrush = QrBrush.Default, light: QrBrush = QrBrush.Unspecified, ball: QrBrush = QrBrush.Unspecified, frame: QrBrush = QrBrush.Unspecified)`
#[named(type)]
pub fn QrColors(
    #[default(QrBrush::Default)] dark: QrBrush,
    #[default(QrBrush::Unspecified)] light: QrBrush,
    #[default(QrBrush::Unspecified)] ball: QrBrush,
    #[default(QrBrush::Unspecified)] frame: QrBrush,
) -> QrColors {
    QrColors { dark, light, ball, frame }
}

impl Default for QrColors {
    fn default() -> QrColors {
        QrColors {
            dark: QrBrush::Default,
            light: QrBrush::Unspecified,
            ball: QrBrush::Unspecified,
            frame: QrBrush::Unspecified,
        }
    }
}

/// A logo in the code's middle (qrose's `QrLogo`): `size` of the code, `padding` around it in `shape`.
#[derive(Clone)]
pub struct QrLogo {
    pub painter: Option<Rc<dyn Painter>>,
    pub size: f32,
    pub padding: QrLogoPadding,
    pub shape: QrLogoShape,
}

impl PartialEq for QrLogo {
    fn eq(&self, o: &QrLogo) -> bool {
        let painters = match (&self.painter, &o.painter) {
            (Some(a), Some(b)) => **a == **b,
            (None, None) => true,
            _ => false,
        };
        painters && self.size == o.size && self.padding == o.padding && self.shape == o.shape
    }
}

impl fmt::Debug for QrLogo {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "QrLogo(painter={}, size={}, padding={:?})", self.painter.is_some(), self.size, self.padding)
    }
}

/// qrose's `QrLogo(…)`.
///
/// Kotlin: `QrLogo(painter: Painter? = null, size: Float = 0.25f, padding: QrLogoPadding = QrLogoPadding.Empty, shape: QrLogoShape = QrLogoShape.Default)`
#[named(type)]
pub fn QrLogo(
    #[default(None)] painter: Option<Rc<dyn Painter>>,
    #[default(0.25)] size: f32,
    #[default(QrLogoPadding::Empty)] padding: QrLogoPadding,
    #[default(QrLogoShape::Default)] shape: QrLogoShape,
) -> QrLogo {
    QrLogo { painter, size, padding, shape }
}

impl Default for QrLogo {
    fn default() -> QrLogo {
        QrLogo { painter: None, size: 0.25, padding: QrLogoPadding::Empty, shape: QrLogoShape::Default }
    }
}

/// What is under the code (qrose's `QrBackground`): a painter and a fill, in `shape`.
#[derive(Clone)]
pub struct QrBackground {
    pub painter: Option<Rc<dyn Painter>>,
    pub fill: Option<Brush>,
    pub shape: Arc<dyn Shape>,
}

impl PartialEq for QrBackground {
    fn eq(&self, o: &QrBackground) -> bool {
        let painters = match (&self.painter, &o.painter) {
            (Some(a), Some(b)) => **a == **b,
            (None, None) => true,
            _ => false,
        };
        painters && self.fill == o.fill && *self.shape == *o.shape
    }
}

impl fmt::Debug for QrBackground {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "QrBackground(painter={}, fill={:?}, shape={:?})", self.painter.is_some(), self.fill, self.shape)
    }
}

/// qrose's `QrBackground(…)`.
///
/// Kotlin: `QrBackground(painter: Painter? = null, fill: Brush? = null, shape: Shape = RectangleShape)`
#[named(type)]
pub fn QrBackground(
    #[default(None)] painter: Option<Rc<dyn Painter>>,
    #[default(None)] fill: Option<Brush>,
    #[default(Arc::new(RectangleShape))] shape: Arc<dyn Shape>,
) -> QrBackground {
    QrBackground { painter, fill, shape }
}

impl Default for QrBackground {
    fn default() -> QrBackground {
        QrBackground { painter: None, fill: None, shape: Arc::new(RectangleShape) }
    }
}

/// Everything a QR code painter draws (qrose's `QrOptions`): `four_eyed` adds an eye at the bottom right (readers
/// may not read it), `scale` draws the code smaller or larger in its place; `quiet_zone` (KompozR's) leaves that many
/// light pixels around the code, which readers need where what is around it isn't light.
#[derive(Clone, PartialEq, Debug)]
pub struct QrOptions {
    pub shapes: QrShapes,
    pub colors: QrColors,
    pub logo: QrLogo,
    pub background: QrBackground,
    pub error_correction_level: QrErrorCorrectionLevel,
    pub four_eyed: bool,
    pub scale: f32,
    pub quiet_zone: i32,
}

/// qrose's `QrOptions(…)`, with KompozR's quiet zone (none by default, as qrose's).
///
/// Kotlin: `QrOptions(shapes: QrShapes = QrShapes(), colors: QrColors = QrColors(), logo: QrLogo = QrLogo(), background: QrBackground = QrBackground(), errorCorrectionLevel: QrErrorCorrectionLevel = QrErrorCorrectionLevel.Auto, fourEyed: Boolean = false, scale: Float = 1f, quietZone: Int = 0)`
#[named(type)]
pub fn QrOptions(
    #[default(QrShapes::default())] shapes: QrShapes,
    #[default(QrColors::default())] colors: QrColors,
    #[default(QrLogo::default())] logo: QrLogo,
    #[default(QrBackground::default())] background: QrBackground,
    #[default(QrErrorCorrectionLevel::Auto)] error_correction_level: QrErrorCorrectionLevel,
    #[default(false)] four_eyed: bool,
    #[default(1.0)] scale: f32,
    #[default(0)] quiet_zone: i32,
) -> QrOptions {
    QrOptions { shapes, colors, logo, background, error_correction_level, four_eyed, scale, quiet_zone }
}

impl Default for QrOptions {
    fn default() -> QrOptions {
        QrOptions {
            shapes: QrShapes::default(),
            colors: QrColors::default(),
            logo: QrLogo::default(),
            background: QrBackground::default(),
            error_correction_level: QrErrorCorrectionLevel::Auto,
            four_eyed: false,
            scale: 1.0,
            quiet_zone: 0,
        }
    }
}

/// qrose's `QrOptions { … }`: the options `block` sets.
///
/// Kotlin: `QrOptions(block: QrOptionsBuilderScope.() -> Unit): QrOptions`
pub fn qr_options(block: impl Fn(&mut QrOptionsBuilderScope)) -> QrOptions {
    let mut scope = QrOptionsBuilderScope { options: QrOptions::default() };
    block(&mut scope);
    scope.options
}

// ---- The builders --------------------------------------------------------------------------------------------------

/// What `rememberQrCodePainter(data) { … }` and `QrOptions { … }` set (qrose's `QrOptionsBuilderScope`).
pub struct QrOptionsBuilderScope {
    pub(crate) options: QrOptions,
}

#[named]
impl QrOptionsBuilderScope {
    pub fn error_correction_level(&self) -> QrErrorCorrectionLevel {
        self.options.error_correction_level
    }
    pub fn set_error_correction_level(&mut self, level: QrErrorCorrectionLevel) {
        self.options.error_correction_level = level;
    }
    pub fn four_eyed(&self) -> bool {
        self.options.four_eyed
    }
    pub fn set_four_eyed(&mut self, four_eyed: bool) {
        self.options.four_eyed = four_eyed;
    }
    pub fn scale(&self) -> f32 {
        self.options.scale
    }
    pub fn set_scale(&mut self, scale: f32) {
        self.options.scale = scale;
    }
    /// KompozR's: light pixels around the code.
    pub fn quiet_zone(&self) -> i32 {
        self.options.quiet_zone
    }
    pub fn set_quiet_zone(&mut self, quiet_zone: i32) {
        self.options.quiet_zone = quiet_zone;
    }

    /// The shapes (qrose's `shapes(centralSymmetry) { … }`).
    ///
    /// Kotlin: `QrOptionsBuilderScope.shapes(centralSymmetry: Boolean = true, block: QrShapesBuilderScope.() -> Unit)`
    pub fn shapes(&mut self, #[default(true)] central_symmetry: bool, block: impl Fn(&mut QrShapesBuilderScope)) {
        self.options.shapes.central_symmetry = central_symmetry;
        let mut scope = QrShapesBuilderScope { shapes: self.options.shapes.clone() };
        block(&mut scope);
        self.options.shapes = scope.shapes;
    }

    /// The brushes (qrose's `colors { … }`).
    ///
    /// Kotlin: `QrOptionsBuilderScope.colors(block: QrColorsBuilderScope.() -> Unit)`
    pub fn colors(&mut self, block: impl Fn(&mut QrColorsBuilderScope)) {
        let mut scope = QrColorsBuilderScope { colors: self.options.colors.clone() };
        block(&mut scope);
        self.options.colors = scope.colors;
    }

    /// The logo (qrose's `logo { … }`).
    ///
    /// Kotlin: `QrOptionsBuilderScope.logo(block: QrLogoBuilderScope.() -> Unit)`
    pub fn logo(&mut self, block: impl Fn(&mut QrLogoBuilderScope)) {
        let mut scope = QrLogoBuilderScope { logo: self.options.logo.clone() };
        block(&mut scope);
        self.options.logo = scope.logo;
    }

    /// The background (qrose's `background { … }`).
    ///
    /// Kotlin: `QrOptionsBuilderScope.background(block: QrBackgroundBuilderScope.() -> Unit)`
    pub fn background(&mut self, block: impl Fn(&mut QrBackgroundBuilderScope)) {
        let mut scope = QrBackgroundBuilderScope { background: self.options.background.clone() };
        block(&mut scope);
        self.options.background = scope.background;
    }
}

/// What `shapes { … }` sets (qrose's `QrShapesBuilderScope`).
pub struct QrShapesBuilderScope {
    shapes: QrShapes,
}

#[named]
impl QrShapesBuilderScope {
    pub fn dark_pixel(&self) -> QrPixelShape {
        self.shapes.dark_pixel.clone()
    }
    pub fn set_dark_pixel(&mut self, shape: QrPixelShape) {
        self.shapes.dark_pixel = shape;
    }
    pub fn light_pixel(&self) -> QrPixelShape {
        self.shapes.light_pixel.clone()
    }
    pub fn set_light_pixel(&mut self, shape: QrPixelShape) {
        self.shapes.light_pixel = shape;
    }
    pub fn ball(&self) -> QrBallShape {
        self.shapes.ball.clone()
    }
    pub fn set_ball(&mut self, shape: QrBallShape) {
        self.shapes.ball = shape;
    }
    pub fn frame(&self) -> QrFrameShape {
        self.shapes.frame.clone()
    }
    pub fn set_frame(&mut self, shape: QrFrameShape) {
        self.shapes.frame = shape;
    }
    /// The code's shape (qrose's `pattern`).
    pub fn pattern(&self) -> QrCodeShape {
        self.shapes.code.clone()
    }
    pub fn set_pattern(&mut self, shape: QrCodeShape) {
        self.shapes.code = shape;
    }
}

/// What `colors { … }` sets (qrose's `QrColorsBuilderScope`).
pub struct QrColorsBuilderScope {
    colors: QrColors,
}

#[named]
impl QrColorsBuilderScope {
    pub fn dark(&self) -> QrBrush {
        self.colors.dark.clone()
    }
    pub fn set_dark(&mut self, brush: QrBrush) {
        self.colors.dark = brush;
    }
    pub fn light(&self) -> QrBrush {
        self.colors.light.clone()
    }
    pub fn set_light(&mut self, brush: QrBrush) {
        self.colors.light = brush;
    }
    pub fn ball(&self) -> QrBrush {
        self.colors.ball.clone()
    }
    pub fn set_ball(&mut self, brush: QrBrush) {
        self.colors.ball = brush;
    }
    pub fn frame(&self) -> QrBrush {
        self.colors.frame.clone()
    }
    pub fn set_frame(&mut self, brush: QrBrush) {
        self.colors.frame = brush;
    }
}

/// What `logo { … }` sets (qrose's `QrLogoBuilderScope`).
pub struct QrLogoBuilderScope {
    logo: QrLogo,
}

#[named]
impl QrLogoBuilderScope {
    pub fn painter(&self) -> Option<Rc<dyn Painter>> {
        self.logo.painter.clone()
    }
    pub fn set_painter(&mut self, painter: Option<Rc<dyn Painter>>) {
        self.logo.painter = painter;
    }
    pub fn size(&self) -> f32 {
        self.logo.size
    }
    pub fn set_size(&mut self, size: f32) {
        self.logo.size = size;
    }
    pub fn padding(&self) -> QrLogoPadding {
        self.logo.padding
    }
    pub fn set_padding(&mut self, padding: QrLogoPadding) {
        self.logo.padding = padding;
    }
    pub fn shape(&self) -> QrLogoShape {
        self.logo.shape.clone()
    }
    pub fn set_shape(&mut self, shape: QrLogoShape) {
        self.logo.shape = shape;
    }
}

/// What `background { … }` sets (qrose's `QrBackgroundBuilderScope`).
pub struct QrBackgroundBuilderScope {
    background: QrBackground,
}

#[named]
impl QrBackgroundBuilderScope {
    pub fn painter(&self) -> Option<Rc<dyn Painter>> {
        self.background.painter.clone()
    }
    pub fn set_painter(&mut self, painter: Option<Rc<dyn Painter>>) {
        self.background.painter = painter;
    }
    pub fn fill(&self) -> Option<Brush> {
        self.background.fill.clone()
    }
    pub fn set_fill(&mut self, fill: Option<Brush>) {
        self.background.fill = fill;
    }
    pub fn shape(&self) -> Arc<dyn Shape> {
        self.background.shape.clone()
    }
    pub fn set_shape(&mut self, shape: Arc<dyn Shape>) {
        self.background.shape = shape;
    }
}

/// A path turned `degrees` about `pivot`.
pub(crate) fn rotated(mut path: Path, degrees: f32, pivot: Offset) -> Path {
    if degrees == 0.0 {
        return path;
    }
    path.translate(Offset::new(-pivot.x, -pivot.y));
    let mut m = Matrix::new();
    m.rotate_z(degrees);
    path.transform(&m);
    path.translate(pivot);
    path
}
