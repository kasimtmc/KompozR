//! Shapes (Compose's `Shape` and foundation's shapes): what backgrounds, borders, clips and shadows take the form
//! of, each making an [`Outline`] in a size, a layout direction and a density. Rectangles, circles, rounded and cut
//! corners (each corner a [`CornerSize`](struct@CornerSize): dp, px or a share of the shorter side), shapes of a
//! path or an outline of one's own, and their lerp.

use crate::geometry::{CornerRadius, RoundRect, Size, lerp};
use crate::path::{Outline, Path};
use crate::unit::{Density, Dp, LayoutDirection};
use kompoz_runtime::named;
use std::any::Any;
use std::fmt;
use std::sync::Arc;

// ---- Shape -----------------------------------------------------------------------------------------------------

/// Equality across shapes of any type, for [`Shape`] (any `PartialEq` type has it).
pub trait ShapeEq: Any {
    /// The shape itself (call it on a `&dyn Shape`, not on what holds one).
    fn shape_as_any(&self) -> &dyn Any;
    /// Whether `other` is a shape of the same type, equal to this.
    fn shape_eq(&self, other: &dyn Any) -> bool;
}

impl<T: PartialEq + Any> ShapeEq for T {
    fn shape_as_any(&self) -> &dyn Any {
        self
    }
    fn shape_eq(&self, other: &dyn Any) -> bool {
        other.downcast_ref::<T>().is_some_and(|o| self == o)
    }
}

/// What backgrounds, borders, clips and shadows take the form of (Compose's Shape): in a size, a layout direction
/// and a density it makes an [`Outline`], from the top left of what it is for. Equal by what it is (its type's
/// `PartialEq`); interpolated by [`lerp_shape`] where its type says how (Compose's Interpolatable).
pub trait Shape: kompoz_runtime::kt::KtClassOf + ShapeEq + fmt::Debug + Send + Sync {
    /// Its outline in `size` (px), mirrored right to left where it has a start and an end (Compose's
    /// createOutline).
    fn create_outline(&self, size: Size, layout_direction: LayoutDirection, density: &Density) -> Outline;

    /// This `fraction` of the way to `other` (none: to nothing, as a shape takes it), or `None` where it can't be
    /// (Compose's Interpolatable.lerp; by default it can't).
    fn lerp(&self, other: Option<&dyn Shape>, fraction: f32) -> Option<Arc<dyn Shape>> {
        let _ = (other, fraction);
        None
    }
}

/// Shapes are equal by what they are: a [`CornerBasedShape`] as the shape of its kind it holds (Kotlin's
/// `CornerBasedShape` is the abstract class of those kinds, a theme's `shapes.medium` a `RoundedCornerShape`).
impl PartialEq for dyn Shape {
    fn eq(&self, other: &dyn Shape) -> bool {
        corner_kind_of(self).shape_eq(corner_kind_of(other).shape_as_any())
    }
}

/// Between two shapes (Compose's Interpolatable.lerp): equal ones switch half way; else `start`'s lerp to `stop`,
/// or `stop`'s back to `start`, or (neither can) a switch half way.
pub fn lerp_shape(start: &Arc<dyn Shape>, stop: &Arc<dyn Shape>, fraction: f32) -> Arc<dyn Shape> {
    let (a, b): (&dyn Shape, &dyn Shape) = (&**start, &**stop);
    if a == b {
        return if fraction < 0.5 { start.clone() } else { stop.clone() };
    }
    a.lerp(Some(b), fraction)
        .or_else(|| b.lerp(Some(a), 1.0 - fraction))
        .unwrap_or_else(|| if fraction < 0.5 { start.clone() } else { stop.clone() })
}

// ---- Rectangle -------------------------------------------------------------------------------------------------

/// The type of [`RectangleShape`](const@RectangleShape).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct RectangleShape {}

/// A rectangle (Compose's RectangleShape).
pub const RectangleShape: RectangleShape = RectangleShape {};

impl fmt::Debug for RectangleShape {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("RectangleShape")
    }
}

impl Shape for RectangleShape {
    fn create_outline(&self, size: Size, _: LayoutDirection, _: &Density) -> Outline {
        Outline::Rectangle(size.to_rect())
    }
}

// ---- Corner sizes ----------------------------------------------------------------------------------------------

#[derive(Clone)]
enum CornerKind {
    Zero,
    Px(f32),
    Dp(Dp),
    Percent(f32),
    Lerp(Arc<(CornerSize, CornerSize, f32)>),
}

/// A corner's size (Compose's CornerSize): dp, px, a percentage of the shape's shorter side, none
/// ([`ZeroCornerSize`]), or one between two others ([`lerp_corner_size`]). `CornerSize(16.dp())`,
/// `CornerSize(4.0)` (px), `CornerSize(50)` (percent).
#[derive(Clone)]
pub struct CornerSize {
    kind: CornerKind,
}

/// A corner of no size (Compose's ZeroCornerSize).
pub const ZeroCornerSize: CornerSize = CornerSize::Zero;

/// `CornerSize(16.dp())`, `CornerSize(4.0)` (px), `CornerSize(50)` (percent): Compose's three constructors.
///
/// Kotlin: `CornerSize(size: Dp)`
pub fn CornerSize(size: impl Into<CornerSize>) -> CornerSize {
    size.into()
}

/// A corner of `size` px (Compose's `CornerSize(size: Float)`).
///
/// Kotlin: `CornerSize(size: Float)`
pub fn corner_size_of_px(size: f32) -> CornerSize {
    CornerSize::px(size)
}

/// A corner of `percent` of the shape's shorter side (Compose's `CornerSize(percent: Int)`).
///
/// Kotlin: `CornerSize(percent: Int)`
pub fn corner_size_of_percent(percent: i32) -> CornerSize {
    CornerSize::percent(percent)
}

impl CornerSize {
    /// A corner of no size (Compose's ZeroCornerSize).
    pub const Zero: CornerSize = CornerSize { kind: CornerKind::Zero };

    pub const fn dp(size: Dp) -> CornerSize {
        CornerSize { kind: CornerKind::Dp(size) }
    }
    pub const fn px(size: f32) -> CornerSize {
        CornerSize { kind: CornerKind::Px(size) }
    }
    /// `percent` of the shape's shorter side. Panics outside 0..=100, as Compose throws.
    pub const fn percent(percent: i32) -> CornerSize {
        if percent < 0 || percent > 100 {
            panic!("The percent should be in the range of [0, 100]");
        }
        CornerSize { kind: CornerKind::Percent(percent as f32) }
    }

    /// Its size in px for a shape of `shape_size` (Compose's toPx).
    pub fn to_px(&self, shape_size: Size, density: &Density) -> f32 {
        match &self.kind {
            CornerKind::Zero => 0.0,
            CornerKind::Px(size) => *size,
            CornerKind::Dp(size) => density.to_px(*size),
            CornerKind::Percent(percent) => shape_size.min_dimension() * (percent / 100.0),
            CornerKind::Lerp(l) => {
                let (a, b, t) = &**l;
                lerp(a.to_px(shape_size, density), b.to_px(shape_size, density), *t)
            }
        }
    }
}

/// By what it is (Compose's data classes); one between two others only to itself and its copies (Compose's
/// object).
impl PartialEq for CornerSize {
    fn eq(&self, o: &CornerSize) -> bool {
        match (&self.kind, &o.kind) {
            (CornerKind::Zero, CornerKind::Zero) => true,
            (CornerKind::Px(a), CornerKind::Px(b)) => a == b,
            (CornerKind::Dp(a), CornerKind::Dp(b)) => a == b,
            (CornerKind::Percent(a), CornerKind::Percent(b)) => a == b,
            (CornerKind::Lerp(a), CornerKind::Lerp(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// Compose's toString.
impl fmt::Debug for CornerSize {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match &self.kind {
            CornerKind::Zero => f.write_str("ZeroCornerSize"),
            CornerKind::Px(size) => write!(f, "CornerSize(size = {size:?}.px)"),
            CornerKind::Dp(size) => write!(f, "CornerSize(size = {:?}.dp)", size.0),
            CornerKind::Percent(percent) => write!(f, "CornerSize(size = {percent:?}%)"),
            CornerKind::Lerp(l) => write!(f, "CornerSize(lerp({:?}, {:?}, {:?}))", l.0, l.1, l.2),
        }
    }
}

impl From<Dp> for CornerSize {
    fn from(size: Dp) -> CornerSize {
        CornerSize::dp(size)
    }
}
/// Px.
impl From<f32> for CornerSize {
    fn from(size: f32) -> CornerSize {
        CornerSize::px(size)
    }
}
/// Px (as f32).
impl From<f64> for CornerSize {
    fn from(size: f64) -> CornerSize {
        CornerSize::px(size as f32)
    }
}
/// A percentage of the shorter side (panics outside 0..=100).
impl From<i32> for CornerSize {
    fn from(percent: i32) -> CornerSize {
        CornerSize::percent(percent)
    }
}

/// A corner `fraction` of the way from `start` to `stop`: their sizes in px mixed when it is resolved (Compose's
/// lerp of CornerSize).
pub fn lerp_corner_size(start: &CornerSize, stop: &CornerSize, fraction: f32) -> CornerSize {
    CornerSize { kind: CornerKind::Lerp(Arc::new((start.clone(), stop.clone(), fraction))) }
}

// ---- Corner-based shapes ---------------------------------------------------------------------------------------

/// Four corners in px for `size`: a side's two together within the shorter side (both shrunk if they wouldn't
/// fit), as Compose's CornerBasedShape resolves them. Panics, as Compose throws, for a negative one.
fn resolve_corners(corners: [&CornerSize; 4], size: Size, density: &Density) -> [f32; 4] {
    let [mut top_start, mut top_end, mut bottom_end, mut bottom_start] = corners.map(|c| c.to_px(size, density));
    let min_dimension = size.min_dimension();
    if top_start + bottom_start > min_dimension {
        let scale = min_dimension / (top_start + bottom_start);
        top_start *= scale;
        bottom_start *= scale;
    }
    if top_end + bottom_end > min_dimension {
        let scale = min_dimension / (top_end + bottom_end);
        top_end *= scale;
        bottom_end *= scale;
    }
    if !(top_start >= 0.0 && top_end >= 0.0 && bottom_end >= 0.0 && bottom_start >= 0.0) {
        panic!(
            "Corner size in Px can't be negative(topStart = {top_start}, topEnd = {top_end}, bottomEnd = \
             {bottom_end}, bottomStart = {bottom_start})!"
        );
    }
    [top_start, top_end, bottom_end, bottom_start]
}

/// A rounded rect of these corners (left, right as drawn), or a rect where they are all none.
fn rounded_outline(size: Size, [tl, tr, br, bl]: [f32; 4]) -> Outline {
    if tl + tr + br + bl == 0.0 {
        return Outline::Rectangle(size.to_rect());
    }
    Outline::Rounded(RoundRect::from_rect(
        size.to_rect(),
        CornerRadius::circular(tl),
        CornerRadius::circular(tr),
        CornerRadius::circular(br),
        CornerRadius::circular(bl),
    ))
}

/// The rect with these corners (left, right as drawn) cut straight, as Compose's CutCornerShape draws it, or a
/// rect where they are all none.
fn cut_outline(size: Size, [tl, tr, br, bl]: [f32; 4]) -> Outline {
    if tl + tr + bl + br == 0.0 {
        return Outline::Rectangle(size.to_rect());
    }
    let (w, h) = (size.width, size.height);
    let mut path = Path::new();
    path.move_to(0.0, tl);
    path.line_to(tl, 0.0);
    path.line_to(w - tr, 0.0);
    path.line_to(w, tr);
    path.line_to(w, h - br);
    path.line_to(w - br, h);
    path.line_to(bl, h);
    path.line_to(0.0, h - bl);
    path.close();
    Outline::Generic(path)
}

/// Start and end corners as drawn: right to left, the start ones on the right.
fn mirrored([ts, te, be, bs]: [f32; 4], layout_direction: LayoutDirection) -> [f32; 4] {
    match layout_direction {
        LayoutDirection::Ltr => [ts, te, be, bs],
        LayoutDirection::Rtl => [te, ts, bs, be],
    }
}

macro_rules! corner_based_shape {
    ($(#[$doc:meta])* $name:ident, [$ts:literal, $te:literal, $be:literal, $bs:literal],
     $variant:ident, |$size:ident, $corners:ident, $direction:ident| $outline:expr) => {
        $(#[$doc])*
        #[derive(Clone, PartialEq)]
        pub struct $name {
            pub top_start: CornerSize,
            pub top_end: CornerSize,
            pub bottom_end: CornerSize,
            pub bottom_start: CornerSize,
        }

        impl $name {
            #[doc = concat!("Each corner its own (", $ts, ", ", $te, ", ", $be, ", ", $bs,
                "): dp, px, a percentage or a [`CornerSize`](struct@CornerSize) each (Compose's four-corner \
                constructors).")]
            pub fn new(
                top_start: impl Into<CornerSize>,
                top_end: impl Into<CornerSize>,
                bottom_end: impl Into<CornerSize>,
                bottom_start: impl Into<CornerSize>,
            ) -> $name {
                $name {
                    top_start: top_start.into(),
                    top_end: top_end.into(),
                    bottom_end: bottom_end.into(),
                    bottom_start: bottom_start.into(),
                }
            }

            /// The same size at all four corners (Compose's copy(all)).
            pub fn copy_all(&self, all: CornerSize) -> $name {
                $name { top_start: all.clone(), top_end: all.clone(), bottom_end: all.clone(), bottom_start: all }
            }

            fn corners(&self) -> [&CornerSize; 4] {
                [&self.top_start, &self.top_end, &self.bottom_end, &self.bottom_start]
            }
        }

        #[named]
        impl $name {
            /// Other corners, the rest its own (Compose's copy).
            pub fn copy(
                &self,
                #[default(self.top_start.clone())] top_start: CornerSize,
                #[default(self.top_end.clone())] top_end: CornerSize,
                #[default(self.bottom_end.clone())] bottom_end: CornerSize,
                #[default(self.bottom_start.clone())] bottom_start: CornerSize,
            ) -> $name {
                $name { top_start, top_end, bottom_end, bottom_start }
            }
        }

        /// Compose's toString.
        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
                write!(
                    f,
                    concat!(stringify!($name), "(", $ts, " = {:?}, ", $te, " = {:?}, ", $be, " = {:?}, ", $bs,
                        " = {:?})"),
                    self.top_start, self.top_end, self.bottom_end, self.bottom_start
                )
            }
        }

        impl Shape for $name {
            fn create_outline(&self, size: Size, layout_direction: LayoutDirection, density: &Density) -> Outline {
                let $size = size;
                let $corners = resolve_corners(self.corners(), size, density);
                let $direction = layout_direction;
                $outline
            }

            /// To one of its type, corner by corner; to a rectangle or nothing as to itself with no corners
            /// (Compose's).
            fn lerp(&self, other: Option<&dyn Shape>, fraction: f32) -> Option<Arc<dyn Shape>> {
                let zero = $name(CornerSize::px(0.0));
                let other = match other {
                    None => &zero,
                    Some(o) if o.shape_as_any().is::<RectangleShape>() => &zero,
                    Some(o) => match o.shape_as_any().downcast_ref::<$name>() {
                        Some(same) => same,
                        None => match o.shape_as_any().downcast_ref::<CornerBasedShape>() {
                            Some(CornerBasedShape::$variant(same)) => same,
                            _ => return None,
                        },
                    },
                };
                let l = |a: &CornerSize, b: &CornerSize| lerp_corner_size(a, b, fraction);
                Some(Arc::new($name {
                    top_start: l(&self.top_start, &other.top_start),
                    top_end: l(&self.top_end, &other.top_end),
                    bottom_end: l(&self.bottom_end, &other.bottom_end),
                    bottom_start: l(&self.bottom_start, &other.bottom_start),
                }))
            }
        }

        impl From<$name> for CornerBasedShape {
            fn from(shape: $name) -> CornerBasedShape {
                CornerBasedShape::$variant(shape)
            }
        }

        /// A corner-based shape is equal to the shape of its kind it holds (Kotlin's subclass equality: a theme's
        /// `shapes.medium == RoundedCornerShape(12.dp)`).
        impl PartialEq<$name> for CornerBasedShape {
            fn eq(&self, other: &$name) -> bool {
                matches!(self, CornerBasedShape::$variant(s) if s == other)
            }
        }

        impl PartialEq<CornerBasedShape> for $name {
            fn eq(&self, other: &CornerBasedShape) -> bool {
                *other == *self
            }
        }
    };
}

corner_based_shape!(
    /// A rect with rounded corners (Compose's RoundedCornerShape): each corner's radius its
    /// [`CornerSize`](struct@CornerSize), a side's two within the shorter side; mirrored right to left (the start on
    /// the right).
    RoundedCornerShape,
    ["topStart", "topEnd", "bottomEnd", "bottomStart"],
    Rounded,
    |size, corners, direction| rounded_outline(size, mirrored(corners, direction))
);

corner_based_shape!(
    /// A rect with its corners cut straight across, as far along each side as its [`CornerSize`](struct@CornerSize)
    /// (Compose's CutCornerShape); mirrored right to left (the start on the right).
    CutCornerShape,
    ["topStart", "topEnd", "bottomEnd", "bottomStart"],
    Cut,
    |size, corners, direction| cut_outline(size, mirrored(corners, direction))
);

corner_based_shape!(
    /// A rect with rounded corners named left and right on the screen, the same right to left (Compose's
    /// AbsoluteRoundedCornerShape): `top_start` is its top left, `top_end` its top right, `bottom_end` its bottom
    /// right, `bottom_start` its bottom left (as Compose's CornerBasedShape names them).
    AbsoluteRoundedCornerShape,
    ["topLeft", "topRight", "bottomRight", "bottomLeft"],
    AbsoluteRounded,
    |size, corners, direction| {
        let _ = direction;
        rounded_outline(size, corners)
    }
);

corner_based_shape!(
    /// A rect with corners cut straight across, named left and right on the screen, the same right to left
    /// (Compose's AbsoluteCutCornerShape); its corners named as
    /// [`AbsoluteRoundedCornerShape`](struct@AbsoluteRoundedCornerShape)'s.
    AbsoluteCutCornerShape,
    ["topLeft", "topRight", "bottomRight", "bottomLeft"],
    AbsoluteCut,
    |size, corners, direction| {
        let _ = direction;
        cut_outline(size, corners)
    }
);

// ---- The corner-based shapes' constructors: Compose's overloads, each a function of its own (the Kotlin syntax and
// the editors know them by their `Kotlin:` lines, a call by parameter name picking one as Kotlin's resolution does) ---

/// A [`RoundedCornerShape`](struct@RoundedCornerShape) of the same size at all four corners: dp (`16.dp()`), px
/// (`4.0`), a percentage (`50`) or a [`CornerSize`](struct@CornerSize).
///
/// Kotlin: `RoundedCornerShape(corner: CornerSize)`
pub fn RoundedCornerShape(corner: impl Into<CornerSize>) -> RoundedCornerShape {
    let c = corner.into();
    RoundedCornerShape::new(c.clone(), c.clone(), c.clone(), c)
}

/// A rect with rounded corners, all four of `size`.
///
/// Kotlin: `RoundedCornerShape(size: Dp)`
pub fn rounded_corner_shape_of_size(size: Dp) -> RoundedCornerShape {
    RoundedCornerShape(size)
}

/// A rect with rounded corners, all four of `size` px.
///
/// Kotlin: `RoundedCornerShape(size: Float)`
pub fn rounded_corner_shape_of_px(size: f32) -> RoundedCornerShape {
    RoundedCornerShape(size)
}

/// A rect with rounded corners, all four of `percent` of the shape's shorter side.
///
/// Kotlin: `RoundedCornerShape(percent: Int)`
pub fn rounded_corner_shape_of_percent(percent: i32) -> RoundedCornerShape {
    RoundedCornerShape(CornerSize::percent(percent))
}

/// A rect with rounded corners, each corner its own [`CornerSize`](struct@CornerSize).
///
/// Kotlin: `RoundedCornerShape(topStart: CornerSize, topEnd: CornerSize, bottomEnd: CornerSize, bottomStart: CornerSize)`
pub fn rounded_corner_shape_of_corners(
    top_start: CornerSize,
    top_end: CornerSize,
    bottom_end: CornerSize,
    bottom_start: CornerSize,
) -> RoundedCornerShape {
    RoundedCornerShape::new(top_start, top_end, bottom_end, bottom_start)
}

/// A rect with rounded corners, each corner its own size, none where left out.
///
/// Kotlin: `RoundedCornerShape(topStart: Dp = 0.dp, topEnd: Dp = 0.dp, bottomEnd: Dp = 0.dp, bottomStart: Dp = 0.dp)`
#[named]
pub fn rounded_corner_shape_dp(
    #[default(Dp(0.0))] top_start: Dp,
    #[default(Dp(0.0))] top_end: Dp,
    #[default(Dp(0.0))] bottom_end: Dp,
    #[default(Dp(0.0))] bottom_start: Dp,
) -> RoundedCornerShape {
    RoundedCornerShape::new(
        CornerSize::dp(top_start),
        CornerSize::dp(top_end),
        CornerSize::dp(bottom_end),
        CornerSize::dp(bottom_start),
    )
}

/// A rect with rounded corners, each corner its own size in px, none where left out.
///
/// Kotlin: `RoundedCornerShape(topStart: Float = 0.0f, topEnd: Float = 0.0f, bottomEnd: Float = 0.0f, bottomStart: Float = 0.0f)`
#[named]
pub fn rounded_corner_shape_px(
    #[default(0.0)] top_start: f32,
    #[default(0.0)] top_end: f32,
    #[default(0.0)] bottom_end: f32,
    #[default(0.0)] bottom_start: f32,
) -> RoundedCornerShape {
    RoundedCornerShape::new(
        CornerSize::px(top_start),
        CornerSize::px(top_end),
        CornerSize::px(bottom_end),
        CornerSize::px(bottom_start),
    )
}

/// A rect with rounded corners, each corner its own percentage of the shape's shorter side, none where left out.
///
/// Kotlin: `RoundedCornerShape(topStartPercent: Int = 0, topEndPercent: Int = 0, bottomEndPercent: Int = 0, bottomStartPercent: Int = 0)`
#[named]
pub fn rounded_corner_shape_percent(
    #[default(0)] top_start_percent: i32,
    #[default(0)] top_end_percent: i32,
    #[default(0)] bottom_end_percent: i32,
    #[default(0)] bottom_start_percent: i32,
) -> RoundedCornerShape {
    RoundedCornerShape::new(
        CornerSize::percent(top_start_percent),
        CornerSize::percent(top_end_percent),
        CornerSize::percent(bottom_end_percent),
        CornerSize::percent(bottom_start_percent),
    )
}

/// A [`CutCornerShape`](struct@CutCornerShape) of the same size at all four corners: dp (`16.dp()`), px
/// (`4.0`), a percentage (`50`) or a [`CornerSize`](struct@CornerSize).
///
/// Kotlin: `CutCornerShape(corner: CornerSize)`
pub fn CutCornerShape(corner: impl Into<CornerSize>) -> CutCornerShape {
    let c = corner.into();
    CutCornerShape::new(c.clone(), c.clone(), c.clone(), c)
}

/// A rect with cut corners, all four of `size`.
///
/// Kotlin: `CutCornerShape(size: Dp)`
pub fn cut_corner_shape_of_size(size: Dp) -> CutCornerShape {
    CutCornerShape(size)
}

/// A rect with cut corners, all four of `size` px.
///
/// Kotlin: `CutCornerShape(size: Float)`
pub fn cut_corner_shape_of_px(size: f32) -> CutCornerShape {
    CutCornerShape(size)
}

/// A rect with cut corners, all four of `percent` of the shape's shorter side.
///
/// Kotlin: `CutCornerShape(percent: Int)`
pub fn cut_corner_shape_of_percent(percent: i32) -> CutCornerShape {
    CutCornerShape(CornerSize::percent(percent))
}

/// A rect with cut corners, each corner its own [`CornerSize`](struct@CornerSize).
///
/// Kotlin: `CutCornerShape(topStart: CornerSize, topEnd: CornerSize, bottomEnd: CornerSize, bottomStart: CornerSize)`
pub fn cut_corner_shape_of_corners(
    top_start: CornerSize,
    top_end: CornerSize,
    bottom_end: CornerSize,
    bottom_start: CornerSize,
) -> CutCornerShape {
    CutCornerShape::new(top_start, top_end, bottom_end, bottom_start)
}

/// A rect with cut corners, each corner its own size, none where left out.
///
/// Kotlin: `CutCornerShape(topStart: Dp = 0.dp, topEnd: Dp = 0.dp, bottomEnd: Dp = 0.dp, bottomStart: Dp = 0.dp)`
#[named]
pub fn cut_corner_shape_dp(
    #[default(Dp(0.0))] top_start: Dp,
    #[default(Dp(0.0))] top_end: Dp,
    #[default(Dp(0.0))] bottom_end: Dp,
    #[default(Dp(0.0))] bottom_start: Dp,
) -> CutCornerShape {
    CutCornerShape::new(
        CornerSize::dp(top_start),
        CornerSize::dp(top_end),
        CornerSize::dp(bottom_end),
        CornerSize::dp(bottom_start),
    )
}

/// A rect with cut corners, each corner its own size in px, none where left out.
///
/// Kotlin: `CutCornerShape(topStart: Float = 0.0f, topEnd: Float = 0.0f, bottomEnd: Float = 0.0f, bottomStart: Float = 0.0f)`
#[named]
pub fn cut_corner_shape_px(
    #[default(0.0)] top_start: f32,
    #[default(0.0)] top_end: f32,
    #[default(0.0)] bottom_end: f32,
    #[default(0.0)] bottom_start: f32,
) -> CutCornerShape {
    CutCornerShape::new(
        CornerSize::px(top_start),
        CornerSize::px(top_end),
        CornerSize::px(bottom_end),
        CornerSize::px(bottom_start),
    )
}

/// A rect with cut corners, each corner its own percentage of the shape's shorter side, none where left out.
///
/// Kotlin: `CutCornerShape(topStartPercent: Int = 0, topEndPercent: Int = 0, bottomEndPercent: Int = 0, bottomStartPercent: Int = 0)`
#[named]
pub fn cut_corner_shape_percent(
    #[default(0)] top_start_percent: i32,
    #[default(0)] top_end_percent: i32,
    #[default(0)] bottom_end_percent: i32,
    #[default(0)] bottom_start_percent: i32,
) -> CutCornerShape {
    CutCornerShape::new(
        CornerSize::percent(top_start_percent),
        CornerSize::percent(top_end_percent),
        CornerSize::percent(bottom_end_percent),
        CornerSize::percent(bottom_start_percent),
    )
}

/// A [`AbsoluteRoundedCornerShape`](struct@AbsoluteRoundedCornerShape) of the same size at all four corners: dp
/// (`16.dp()`), px (`4.0`), a percentage (`50`) or a [`CornerSize`](struct@CornerSize).
///
/// Kotlin: `AbsoluteRoundedCornerShape(corner: CornerSize)`
pub fn AbsoluteRoundedCornerShape(corner: impl Into<CornerSize>) -> AbsoluteRoundedCornerShape {
    let c = corner.into();
    AbsoluteRoundedCornerShape::new(c.clone(), c.clone(), c.clone(), c)
}

/// A rect with rounded corners named left and right, all four of `size`.
///
/// Kotlin: `AbsoluteRoundedCornerShape(size: Dp)`
pub fn absolute_rounded_corner_shape_of_size(size: Dp) -> AbsoluteRoundedCornerShape {
    AbsoluteRoundedCornerShape(size)
}

/// A rect with rounded corners named left and right, all four of `size` px.
///
/// Kotlin: `AbsoluteRoundedCornerShape(size: Float)`
pub fn absolute_rounded_corner_shape_of_px(size: f32) -> AbsoluteRoundedCornerShape {
    AbsoluteRoundedCornerShape(size)
}

/// A rect with rounded corners named left and right, all four of `percent` of the shape's shorter side.
///
/// Kotlin: `AbsoluteRoundedCornerShape(percent: Int)`
pub fn absolute_rounded_corner_shape_of_percent(percent: i32) -> AbsoluteRoundedCornerShape {
    AbsoluteRoundedCornerShape(CornerSize::percent(percent))
}

/// A rect with rounded corners named left and right, each corner its own [`CornerSize`](struct@CornerSize).
///
/// Kotlin: `AbsoluteRoundedCornerShape(topLeft: CornerSize, topRight: CornerSize, bottomRight: CornerSize, bottomLeft: CornerSize)`
pub fn absolute_rounded_corner_shape_of_corners(
    top_left: CornerSize,
    top_right: CornerSize,
    bottom_right: CornerSize,
    bottom_left: CornerSize,
) -> AbsoluteRoundedCornerShape {
    AbsoluteRoundedCornerShape::new(top_left, top_right, bottom_right, bottom_left)
}

/// A rect with rounded corners named left and right, each corner its own size, none where left out.
///
/// Kotlin: `AbsoluteRoundedCornerShape(topLeft: Dp = 0.dp, topRight: Dp = 0.dp, bottomRight: Dp = 0.dp, bottomLeft: Dp = 0.dp)`
#[named]
pub fn absolute_rounded_corner_shape_dp(
    #[default(Dp(0.0))] top_left: Dp,
    #[default(Dp(0.0))] top_right: Dp,
    #[default(Dp(0.0))] bottom_right: Dp,
    #[default(Dp(0.0))] bottom_left: Dp,
) -> AbsoluteRoundedCornerShape {
    AbsoluteRoundedCornerShape::new(
        CornerSize::dp(top_left),
        CornerSize::dp(top_right),
        CornerSize::dp(bottom_right),
        CornerSize::dp(bottom_left),
    )
}

/// A rect with rounded corners named left and right, each corner its own size in px, none where left out.
///
/// Kotlin: `AbsoluteRoundedCornerShape(topLeft: Float = 0.0f, topRight: Float = 0.0f, bottomRight: Float = 0.0f, bottomLeft: Float = 0.0f)`
#[named]
pub fn absolute_rounded_corner_shape_px(
    #[default(0.0)] top_left: f32,
    #[default(0.0)] top_right: f32,
    #[default(0.0)] bottom_right: f32,
    #[default(0.0)] bottom_left: f32,
) -> AbsoluteRoundedCornerShape {
    AbsoluteRoundedCornerShape::new(
        CornerSize::px(top_left),
        CornerSize::px(top_right),
        CornerSize::px(bottom_right),
        CornerSize::px(bottom_left),
    )
}

/// A rect with rounded corners named left and right, each corner its own percentage of the shape's shorter side,
/// none where left out.
///
/// Kotlin: `AbsoluteRoundedCornerShape(topLeftPercent: Int = 0, topRightPercent: Int = 0, bottomRightPercent: Int = 0, bottomLeftPercent: Int = 0)`
#[named]
pub fn absolute_rounded_corner_shape_percent(
    #[default(0)] top_left_percent: i32,
    #[default(0)] top_right_percent: i32,
    #[default(0)] bottom_right_percent: i32,
    #[default(0)] bottom_left_percent: i32,
) -> AbsoluteRoundedCornerShape {
    AbsoluteRoundedCornerShape::new(
        CornerSize::percent(top_left_percent),
        CornerSize::percent(top_right_percent),
        CornerSize::percent(bottom_right_percent),
        CornerSize::percent(bottom_left_percent),
    )
}

/// A [`AbsoluteCutCornerShape`](struct@AbsoluteCutCornerShape) of the same size at all four corners: dp (`16.dp()`), px
/// (`4.0`), a percentage (`50`) or a [`CornerSize`](struct@CornerSize).
///
/// Kotlin: `AbsoluteCutCornerShape(corner: CornerSize)`
pub fn AbsoluteCutCornerShape(corner: impl Into<CornerSize>) -> AbsoluteCutCornerShape {
    let c = corner.into();
    AbsoluteCutCornerShape::new(c.clone(), c.clone(), c.clone(), c)
}

/// A rect with cut corners named left and right, all four of `size`.
///
/// Kotlin: `AbsoluteCutCornerShape(size: Dp)`
pub fn absolute_cut_corner_shape_of_size(size: Dp) -> AbsoluteCutCornerShape {
    AbsoluteCutCornerShape(size)
}

/// A rect with cut corners named left and right, all four of `size` px.
///
/// Kotlin: `AbsoluteCutCornerShape(size: Float)`
pub fn absolute_cut_corner_shape_of_px(size: f32) -> AbsoluteCutCornerShape {
    AbsoluteCutCornerShape(size)
}

/// A rect with cut corners named left and right, all four of `percent` of the shape's shorter side.
///
/// Kotlin: `AbsoluteCutCornerShape(percent: Int)`
pub fn absolute_cut_corner_shape_of_percent(percent: i32) -> AbsoluteCutCornerShape {
    AbsoluteCutCornerShape(CornerSize::percent(percent))
}

/// A rect with cut corners named left and right, each corner its own [`CornerSize`](struct@CornerSize).
///
/// Kotlin: `AbsoluteCutCornerShape(topLeft: CornerSize, topRight: CornerSize, bottomRight: CornerSize, bottomLeft: CornerSize)`
pub fn absolute_cut_corner_shape_of_corners(
    top_left: CornerSize,
    top_right: CornerSize,
    bottom_right: CornerSize,
    bottom_left: CornerSize,
) -> AbsoluteCutCornerShape {
    AbsoluteCutCornerShape::new(top_left, top_right, bottom_right, bottom_left)
}

/// A rect with cut corners named left and right, each corner its own size, none where left out.
///
/// Kotlin: `AbsoluteCutCornerShape(topLeft: Dp = 0.dp, topRight: Dp = 0.dp, bottomRight: Dp = 0.dp, bottomLeft: Dp = 0.dp)`
#[named]
pub fn absolute_cut_corner_shape_dp(
    #[default(Dp(0.0))] top_left: Dp,
    #[default(Dp(0.0))] top_right: Dp,
    #[default(Dp(0.0))] bottom_right: Dp,
    #[default(Dp(0.0))] bottom_left: Dp,
) -> AbsoluteCutCornerShape {
    AbsoluteCutCornerShape::new(
        CornerSize::dp(top_left),
        CornerSize::dp(top_right),
        CornerSize::dp(bottom_right),
        CornerSize::dp(bottom_left),
    )
}

/// A rect with cut corners named left and right, each corner its own size in px, none where left out.
///
/// Kotlin: `AbsoluteCutCornerShape(topLeft: Float = 0.0f, topRight: Float = 0.0f, bottomRight: Float = 0.0f, bottomLeft: Float = 0.0f)`
#[named]
pub fn absolute_cut_corner_shape_px(
    #[default(0.0)] top_left: f32,
    #[default(0.0)] top_right: f32,
    #[default(0.0)] bottom_right: f32,
    #[default(0.0)] bottom_left: f32,
) -> AbsoluteCutCornerShape {
    AbsoluteCutCornerShape::new(
        CornerSize::px(top_left),
        CornerSize::px(top_right),
        CornerSize::px(bottom_right),
        CornerSize::px(bottom_left),
    )
}

/// A rect with cut corners named left and right, each corner its own percentage of the shape's shorter side,
/// none where left out.
///
/// Kotlin: `AbsoluteCutCornerShape(topLeftPercent: Int = 0, topRightPercent: Int = 0, bottomRightPercent: Int = 0, bottomLeftPercent: Int = 0)`
#[named]
pub fn absolute_cut_corner_shape_percent(
    #[default(0)] top_left_percent: i32,
    #[default(0)] top_right_percent: i32,
    #[default(0)] bottom_right_percent: i32,
    #[default(0)] bottom_left_percent: i32,
) -> AbsoluteCutCornerShape {
    AbsoluteCutCornerShape::new(
        CornerSize::percent(top_left_percent),
        CornerSize::percent(top_right_percent),
        CornerSize::percent(bottom_right_percent),
        CornerSize::percent(bottom_left_percent),
    )
}

/// A circle, or the pill or round-ended shape of a rect that isn't square (Compose's CircleShape: corners of 50
/// percent).
pub const CircleShape: RoundedCornerShape = RoundedCornerShape {
    top_start: CornerSize { kind: CornerKind::Percent(50.0) },
    top_end: CornerSize { kind: CornerKind::Percent(50.0) },
    bottom_end: CornerSize { kind: CornerKind::Percent(50.0) },
    bottom_start: CornerSize { kind: CornerKind::Percent(50.0) },
};

/// Any of the shapes made of four [`CornerSize`](struct@CornerSize)s (Compose's CornerBasedShape, as a theme's
/// shapes hold them).
#[derive(Clone, PartialEq, Debug)]
pub enum CornerBasedShape {
    Rounded(RoundedCornerShape),
    Cut(CutCornerShape),
    AbsoluteRounded(AbsoluteRoundedCornerShape),
    AbsoluteCut(AbsoluteCutCornerShape),
}

macro_rules! each_corner_shape {
    ($self:expr, $s:ident => $e:expr) => {
        match $self {
            CornerBasedShape::Rounded($s) => $e,
            CornerBasedShape::Cut($s) => $e,
            CornerBasedShape::AbsoluteRounded($s) => $e,
            CornerBasedShape::AbsoluteCut($s) => $e,
        }
    };
}

/// The shape of its kind a [`CornerBasedShape`] holds, any other shape itself.
fn corner_kind_of(shape: &dyn Shape) -> &dyn Shape {
    match shape.shape_as_any().downcast_ref::<CornerBasedShape>() {
        Some(corner_based) => each_corner_shape!(corner_based, s => s as &dyn Shape),
        None => shape,
    }
}

impl CornerBasedShape {
    pub fn top_start(&self) -> &CornerSize {
        each_corner_shape!(self, s => &s.top_start)
    }
    pub fn top_end(&self) -> &CornerSize {
        each_corner_shape!(self, s => &s.top_end)
    }
    pub fn bottom_end(&self) -> &CornerSize {
        each_corner_shape!(self, s => &s.bottom_end)
    }
    pub fn bottom_start(&self) -> &CornerSize {
        each_corner_shape!(self, s => &s.bottom_start)
    }
    /// The same size at all four corners (Compose's copy(all)).
    pub fn copy_all(&self, all: CornerSize) -> CornerBasedShape {
        each_corner_shape!(self, s => s.copy_all(all).into())
    }
}

#[named]
impl CornerBasedShape {
    /// Other corners, the rest its own, of the same kind (Compose's copy).
    pub fn copy(
        &self,
        #[default(self.top_start().clone())] top_start: CornerSize,
        #[default(self.top_end().clone())] top_end: CornerSize,
        #[default(self.bottom_end().clone())] bottom_end: CornerSize,
        #[default(self.bottom_start().clone())] bottom_start: CornerSize,
    ) -> CornerBasedShape {
        let corners = (top_start, top_end, bottom_end, bottom_start);
        match self {
            CornerBasedShape::Rounded(_) => RoundedCornerShape::new(corners.0, corners.1, corners.2, corners.3).into(),
            CornerBasedShape::Cut(_) => CutCornerShape::new(corners.0, corners.1, corners.2, corners.3).into(),
            CornerBasedShape::AbsoluteRounded(_) => {
                AbsoluteRoundedCornerShape::new(corners.0, corners.1, corners.2, corners.3).into()
            }
            CornerBasedShape::AbsoluteCut(_) => {
                AbsoluteCutCornerShape::new(corners.0, corners.1, corners.2, corners.3).into()
            }
        }
    }
}

impl Shape for CornerBasedShape {
    fn create_outline(&self, size: Size, layout_direction: LayoutDirection, density: &Density) -> Outline {
        each_corner_shape!(self, s => s.create_outline(size, layout_direction, density))
    }
    fn lerp(&self, other: Option<&dyn Shape>, fraction: f32) -> Option<Arc<dyn Shape>> {
        each_corner_shape!(self, s => s.lerp(other, fraction))
    }
}

// ---- Shapes of one's own ---------------------------------------------------------------------------------------

type BuildPath = dyn Fn(&mut Path, Size, LayoutDirection) + Send + Sync;

/// A shape made by a path built in its size and layout direction, then closed (Compose's GenericShape):
/// `GenericShape(|path, size, _| { path.move_to(size.width / 2.0, 0.0); … })`. Equal only to itself and its
/// copies.
#[derive(Clone)]
pub struct GenericShape {
    builder: Arc<BuildPath>,
}

pub fn GenericShape(builder: impl Fn(&mut Path, Size, LayoutDirection) + Send + Sync + 'static) -> GenericShape {
    GenericShape { builder: Arc::new(builder) }
}

impl PartialEq for GenericShape {
    fn eq(&self, o: &GenericShape) -> bool {
        Arc::ptr_eq(&self.builder, &o.builder)
    }
}

impl fmt::Debug for GenericShape {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "GenericShape({:p})", Arc::as_ptr(&self.builder))
    }
}

impl Shape for GenericShape {
    fn create_outline(&self, size: Size, layout_direction: LayoutDirection, _: &Density) -> Outline {
        let mut path = Path::new();
        (self.builder)(&mut path, size, layout_direction);
        path.close();
        Outline::Generic(path)
    }
}

type MakeOutline = dyn Fn(Size, LayoutDirection, &Density) -> Outline + Send + Sync;

/// A shape whose outline `create_outline` makes (what Compose writes as an `object : Shape`). Equal only to itself
/// and its copies.
#[derive(Clone)]
pub struct OutlineShape {
    create: Arc<MakeOutline>,
}

pub fn OutlineShape(
    create_outline: impl Fn(Size, LayoutDirection, &Density) -> Outline + Send + Sync + 'static,
) -> OutlineShape {
    OutlineShape { create: Arc::new(create_outline) }
}

impl PartialEq for OutlineShape {
    fn eq(&self, o: &OutlineShape) -> bool {
        Arc::ptr_eq(&self.create, &o.create)
    }
}

impl fmt::Debug for OutlineShape {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "OutlineShape({:p})", Arc::as_ptr(&self.create))
    }
}

impl Shape for OutlineShape {
    fn create_outline(&self, size: Size, layout_direction: LayoutDirection, density: &Density) -> Outline {
        (self.create)(size, layout_direction, density)
    }
}

// ---- A shared shape compared with a shape of a kind ------------------------------------------------------------

/// A shared shape (`Arc<dyn Shape>`, what Kotlin types `Shape`) is equal to a shape of a kind as the two shapes are,
/// either way round (Kotlin's `equals` through the `Shape` interface: `shapes.pressedShape == CircleShape`).
macro_rules! shared_shape_eq {
    ($($name:ty),* $(,)?) => {
        $(
            impl PartialEq<$name> for Arc<dyn Shape> {
                fn eq(&self, other: &$name) -> bool {
                    let other: &dyn Shape = other;
                    **self == *other
                }
            }

            impl PartialEq<Arc<dyn Shape>> for $name {
                fn eq(&self, other: &Arc<dyn Shape>) -> bool {
                    *other == *self
                }
            }
        )*
    };
}

shared_shape_eq!(
    RectangleShape,
    RoundedCornerShape,
    CutCornerShape,
    AbsoluteRoundedCornerShape,
    AbsoluteCutCornerShape,
    CornerBasedShape,
    GenericShape,
    OutlineShape,
);

// ---- A shared shape cast to a shape of a kind (Kotlin's `shape as RoundedCornerShape`) ---------------------------

/// A shared shape (`Arc<dyn Shape>`, what Kotlin types `Shape`) as a shape of a kind, if it is one (Kotlin's
/// `shape as RoundedCornerShape` / `as?`): the shape itself, or the kind a corner-based shape holds (Kotlin's
/// `CornerBasedShape` is the kinds' abstract class: a theme's `shapes.small` is a `RoundedCornerShape`).
macro_rules! shared_shape_as {
    ($($name:ident => $variant:ident),* $(,)?) => {
        $(
            impl kompoz_runtime::kt::KtAs<$name> for Arc<dyn Shape> {
                fn kt_as_safe(&self) -> Option<$name> {
                    let any = (**self).shape_as_any();
                    if let Some(shape) = any.downcast_ref::<$name>() {
                        return Some(shape.clone());
                    }
                    match any.downcast_ref::<CornerBasedShape>() {
                        Some(CornerBasedShape::$variant(shape)) => Some(shape.clone()),
                        _ => None,
                    }
                }
            }
        )*
    };
}

shared_shape_as!(
    RoundedCornerShape => Rounded,
    CutCornerShape => Cut,
    AbsoluteRoundedCornerShape => AbsoluteRounded,
    AbsoluteCutCornerShape => AbsoluteCut,
);

impl kompoz_runtime::kt::KtAs<CornerBasedShape> for Arc<dyn Shape> {
    fn kt_as_safe(&self) -> Option<CornerBasedShape> {
        let any = (**self).shape_as_any();
        if let Some(shape) = any.downcast_ref::<CornerBasedShape>() {
            return Some(shape.clone());
        }
        any.downcast_ref::<RoundedCornerShape>()
            .map(|s| CornerBasedShape::from(s.clone()))
            .or_else(|| any.downcast_ref::<CutCornerShape>().map(|s| CornerBasedShape::from(s.clone())))
            .or_else(|| any.downcast_ref::<AbsoluteRoundedCornerShape>().map(|s| CornerBasedShape::from(s.clone())))
            .or_else(|| any.downcast_ref::<AbsoluteCutCornerShape>().map(|s| CornerBasedShape::from(s.clone())))
    }
}

impl kompoz_runtime::kt::KtAs<RectangleShape> for Arc<dyn Shape> {
    fn kt_as_safe(&self) -> Option<RectangleShape> {
        (**self).shape_as_any().downcast_ref::<RectangleShape>().cloned()
    }
}
