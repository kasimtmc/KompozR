//! Alignments, as Compose's `Alignment`: where a box of one size goes in a space of another, by biases from -1 (the
//! start or top) to 1 (the end or bottom), mirrored right to left (or not, the absolute ones).

use kompoz_graphics::{IntOffset, IntSize, LayoutDirection};
use kompoz_runtime::kt::KtToString;
use std::fmt;
use std::ops::Add;
use std::rc::Rc;

/// Kotlin's `roundToInt` on a float (Math.round: a half up).
fn round(v: f32) -> i32 {
    (v + 0.5).floor() as i32
}

/// Where a box goes in a space, both ways (Compose's Alignment): by biases ([`BiasAlignment`], mirrored right to
/// left), by absolute biases ([`BiasAbsoluteAlignment`], not mirrored), or as a function says.
#[derive(Clone)]
pub enum Alignment {
    Bias(BiasAlignment),
    Absolute(BiasAbsoluteAlignment),
    Custom(Rc<dyn Fn(IntSize, IntSize, LayoutDirection) -> IntOffset>),
}

impl Alignment {
    pub const TopStart: Alignment = Alignment::Bias(BiasAlignment::new(-1.0, -1.0));
    pub const TopCenter: Alignment = Alignment::Bias(BiasAlignment::new(0.0, -1.0));
    pub const TopEnd: Alignment = Alignment::Bias(BiasAlignment::new(1.0, -1.0));
    pub const CenterStart: Alignment = Alignment::Bias(BiasAlignment::new(-1.0, 0.0));
    pub const Center: Alignment = Alignment::Bias(BiasAlignment::new(0.0, 0.0));
    pub const CenterEnd: Alignment = Alignment::Bias(BiasAlignment::new(1.0, 0.0));
    pub const BottomStart: Alignment = Alignment::Bias(BiasAlignment::new(-1.0, 1.0));
    pub const BottomCenter: Alignment = Alignment::Bias(BiasAlignment::new(0.0, 1.0));
    pub const BottomEnd: Alignment = Alignment::Bias(BiasAlignment::new(1.0, 1.0));

    pub const Top: VerticalAlignment = VerticalAlignment::Bias(-1.0);
    pub const CenterVertically: VerticalAlignment = VerticalAlignment::Bias(0.0);
    pub const Bottom: VerticalAlignment = VerticalAlignment::Bias(1.0);

    pub const Start: HorizontalAlignment = HorizontalAlignment::Bias(-1.0);
    pub const CenterHorizontally: HorizontalAlignment = HorizontalAlignment::Bias(0.0);
    pub const End: HorizontalAlignment = HorizontalAlignment::Bias(1.0);

    /// An alignment a function works out (Compose's `Alignment { size, space, layoutDirection -> … }`).
    pub fn custom(align: impl Fn(IntSize, IntSize, LayoutDirection) -> IntOffset + 'static) -> Alignment {
        Alignment::Custom(Rc::new(align))
    }

    /// Where a box of `size` goes in `space` (from its top left).
    pub fn align(&self, size: IntSize, space: IntSize, layout_direction: LayoutDirection) -> IntOffset {
        match self {
            Alignment::Bias(b) => b.align(size, space, layout_direction),
            Alignment::Absolute(b) => b.align(size, space, layout_direction),
            Alignment::Custom(f) => f(size, space, layout_direction),
        }
    }
}

impl PartialEq for Alignment {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Alignment::Bias(a), Alignment::Bias(b)) => a == b,
            (Alignment::Absolute(a), Alignment::Absolute(b)) => a == b,
            (Alignment::Custom(a), Alignment::Custom(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// Writes `Name(bias=…)`, the bias as Kotlin writes a `Float` (`-1.0`): the `toString()` of Compose's data classes
/// `BiasAlignment.Horizontal`, `BiasAlignment.Vertical` and `BiasAbsoluteAlignment.Horizontal`.
fn write_bias(out: &mut String, name: &str, bias: f32) {
    out.push_str(name);
    out.push_str("(bias=");
    bias.kt_write(out);
    out.push(')');
}

/// Writes `Name(horizontalBias=…, verticalBias=…)`: the `toString()` of Compose's data classes `BiasAlignment` and
/// `BiasAbsoluteAlignment`.
fn write_biases(out: &mut String, name: &str, horizontal: f32, vertical: f32) {
    out.push_str(name);
    out.push_str("(horizontalBias=");
    horizontal.kt_write(out);
    out.push_str(", verticalBias=");
    vertical.kt_write(out);
    out.push(')');
}

/// Implements `Debug` as the type's Kotlin `toString()`, Compose's text.
macro_rules! debug_as_kotlin {
    ($($t:ty),*) => {$(
        impl fmt::Debug for $t {
            fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str(&self.kt_to_string())
            }
        }
    )*};
}

debug_as_kotlin!(Alignment, HorizontalAlignment, VerticalAlignment, BiasAlignment, BiasAbsoluteAlignment);

/// Compose's text: a bias alignment's data class `toString()` (`BiasAlignment(horizontalBias=-1.0,
/// verticalBias=-1.0)`); an alignment a function works out has no text of its own in Compose (a lambda's or a
/// private class's identity), here `Alignment(custom)`.
impl KtToString for Alignment {
    fn kt_write(&self, out: &mut String) {
        match self {
            Alignment::Bias(b) => b.kt_write(out),
            Alignment::Absolute(b) => b.kt_write(out),
            Alignment::Custom(_) => out.push_str("Alignment(custom)"),
        }
    }
}

/// Where a box goes across (Compose's Alignment.Horizontal).
///
/// Kotlin: `Alignment.Horizontal`
#[derive(Clone)]
pub enum HorizontalAlignment {
    /// From -1 (the start) to 1 (the end), mirrored right to left.
    Bias(f32),
    /// From -1 (the left) to 1 (the right), whatever the direction.
    Absolute(f32),
    Custom(Rc<dyn Fn(i32, i32, LayoutDirection) -> i32>),
}

impl HorizontalAlignment {
    pub fn custom(align: impl Fn(i32, i32, LayoutDirection) -> i32 + 'static) -> HorizontalAlignment {
        HorizontalAlignment::Custom(Rc::new(align))
    }

    /// Where a line of `size` goes in `space`.
    pub fn align(&self, size: i32, space: i32, layout_direction: LayoutDirection) -> i32 {
        let center = (space - size) as f32 / 2.0;
        match self {
            HorizontalAlignment::Bias(bias) => {
                let resolved = if layout_direction == LayoutDirection::Ltr { *bias } else { -bias };
                round(center * (1.0 + resolved))
            }
            HorizontalAlignment::Absolute(bias) => round(center * (1.0 + bias)),
            HorizontalAlignment::Custom(f) => f(size, space, layout_direction),
        }
    }
}

impl PartialEq for HorizontalAlignment {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (HorizontalAlignment::Bias(a), HorizontalAlignment::Bias(b)) => a == b,
            (HorizontalAlignment::Absolute(a), HorizontalAlignment::Absolute(b)) => a == b,
            (HorizontalAlignment::Custom(a), HorizontalAlignment::Custom(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// Compose's text: `Horizontal(bias=-1.0)`, both for `BiasAlignment.Horizontal` and `BiasAbsoluteAlignment.Horizontal`
/// (data classes of the same simple name); a function's has none of its own in Compose, here `Horizontal(custom)`.
impl KtToString for HorizontalAlignment {
    fn kt_write(&self, out: &mut String) {
        match self {
            HorizontalAlignment::Bias(b) | HorizontalAlignment::Absolute(b) => write_bias(out, "Horizontal", *b),
            HorizontalAlignment::Custom(_) => out.push_str("Horizontal(custom)"),
        }
    }
}

/// Where a box goes down (Compose's Alignment.Vertical).
///
/// Kotlin: `Alignment.Vertical`
#[derive(Clone)]
pub enum VerticalAlignment {
    /// From -1 (the top) to 1 (the bottom).
    Bias(f32),
    Custom(Rc<dyn Fn(i32, i32) -> i32>),
}

impl VerticalAlignment {
    pub fn custom(align: impl Fn(i32, i32) -> i32 + 'static) -> VerticalAlignment {
        VerticalAlignment::Custom(Rc::new(align))
    }

    pub fn align(&self, size: i32, space: i32) -> i32 {
        match self {
            VerticalAlignment::Bias(bias) => round((space - size) as f32 / 2.0 * (1.0 + bias)),
            VerticalAlignment::Custom(f) => f(size, space),
        }
    }
}

impl PartialEq for VerticalAlignment {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (VerticalAlignment::Bias(a), VerticalAlignment::Bias(b)) => a == b,
            (VerticalAlignment::Custom(a), VerticalAlignment::Custom(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// Compose's text: `Vertical(bias=-1.0)` (`BiasAlignment.Vertical`); a function's has none of its own in Compose,
/// here `Vertical(custom)`.
impl KtToString for VerticalAlignment {
    fn kt_write(&self, out: &mut String) {
        match self {
            VerticalAlignment::Bias(b) => write_bias(out, "Vertical", *b),
            VerticalAlignment::Custom(_) => out.push_str("Vertical(custom)"),
        }
    }
}

/// `horizontal + vertical`: the two together (Compose's `Alignment.Horizontal.plus`).
impl Add<VerticalAlignment> for HorizontalAlignment {
    type Output = Alignment;
    fn add(self, vertical: VerticalAlignment) -> Alignment {
        match (&self, &vertical) {
            (HorizontalAlignment::Bias(h), VerticalAlignment::Bias(v)) => Alignment::Bias(BiasAlignment::new(*h, *v)),
            (HorizontalAlignment::Absolute(h), VerticalAlignment::Bias(v)) => {
                Alignment::Absolute(BiasAbsoluteAlignment::new(*h, *v))
            }
            _ => Alignment::custom(move |size, space, dir| {
                IntOffset::new(self.align(size.width, space.width, dir), vertical.align(size.height, space.height))
            }),
        }
    }
}

/// `vertical + horizontal` (Compose's `Alignment.Vertical.plus`).
impl Add<HorizontalAlignment> for VerticalAlignment {
    type Output = Alignment;
    fn add(self, horizontal: HorizontalAlignment) -> Alignment {
        horizontal + self
    }
}

/// An alignment by biases, the horizontal one mirrored right to left (Compose's BiasAlignment).
#[derive(Clone, Copy, PartialEq)]
pub struct BiasAlignment {
    pub horizontal_bias: f32,
    pub vertical_bias: f32,
}

impl BiasAlignment {
    pub const fn new(horizontal_bias: f32, vertical_bias: f32) -> BiasAlignment {
        BiasAlignment { horizontal_bias, vertical_bias }
    }

    pub fn align(&self, size: IntSize, space: IntSize, layout_direction: LayoutDirection) -> IntOffset {
        let center_x = (space.width - size.width) as f32 / 2.0;
        let center_y = (space.height - size.height) as f32 / 2.0;
        let resolved =
            if layout_direction == LayoutDirection::Ltr { self.horizontal_bias } else { -self.horizontal_bias };
        IntOffset::new(round(center_x * (1.0 + resolved)), round(center_y * (1.0 + self.vertical_bias)))
    }

    /// Compose's `BiasAlignment.Horizontal(bias)`.
    pub const fn horizontal(bias: f32) -> HorizontalAlignment {
        HorizontalAlignment::Bias(bias)
    }

    /// Compose's `BiasAlignment.Vertical(bias)`.
    pub const fn vertical(bias: f32) -> VerticalAlignment {
        VerticalAlignment::Bias(bias)
    }
}

impl KtToString for BiasAlignment {
    fn kt_write(&self, out: &mut String) {
        write_biases(out, "BiasAlignment", self.horizontal_bias, self.vertical_bias);
    }
}

impl From<BiasAlignment> for Alignment {
    fn from(b: BiasAlignment) -> Alignment {
        Alignment::Bias(b)
    }
}

/// An alignment by biases from the left, whatever the layout direction (Compose's BiasAbsoluteAlignment).
#[derive(Clone, Copy, PartialEq)]
pub struct BiasAbsoluteAlignment {
    pub horizontal_bias: f32,
    pub vertical_bias: f32,
}

impl BiasAbsoluteAlignment {
    pub const fn new(horizontal_bias: f32, vertical_bias: f32) -> BiasAbsoluteAlignment {
        BiasAbsoluteAlignment { horizontal_bias, vertical_bias }
    }

    pub fn align(&self, size: IntSize, space: IntSize, _layout_direction: LayoutDirection) -> IntOffset {
        let remaining_x = (space.width - size.width) as f32;
        let remaining_y = (space.height - size.height) as f32;
        let x = round(remaining_x / 2.0 * (1.0 + self.horizontal_bias));
        let y = round(remaining_y / 2.0 * (1.0 + self.vertical_bias));
        IntOffset::new(x, y)
    }

    /// Compose's `BiasAbsoluteAlignment.Horizontal(bias)`.
    pub const fn horizontal(bias: f32) -> HorizontalAlignment {
        HorizontalAlignment::Absolute(bias)
    }
}

impl KtToString for BiasAbsoluteAlignment {
    fn kt_write(&self, out: &mut String) {
        write_biases(out, "BiasAbsoluteAlignment", self.horizontal_bias, self.vertical_bias);
    }
}

impl From<BiasAbsoluteAlignment> for Alignment {
    fn from(b: BiasAbsoluteAlignment) -> Alignment {
        Alignment::Absolute(b)
    }
}

/// Alignments that don't mirror right to left (Compose's AbsoluteAlignment).
pub struct AbsoluteAlignment;

impl AbsoluteAlignment {
    pub const TopLeft: Alignment = Alignment::Absolute(BiasAbsoluteAlignment::new(-1.0, -1.0));
    pub const TopRight: Alignment = Alignment::Absolute(BiasAbsoluteAlignment::new(1.0, -1.0));
    pub const CenterLeft: Alignment = Alignment::Absolute(BiasAbsoluteAlignment::new(-1.0, 0.0));
    pub const CenterRight: Alignment = Alignment::Absolute(BiasAbsoluteAlignment::new(1.0, 0.0));
    pub const BottomLeft: Alignment = Alignment::Absolute(BiasAbsoluteAlignment::new(-1.0, 1.0));
    pub const BottomRight: Alignment = Alignment::Absolute(BiasAbsoluteAlignment::new(1.0, 1.0));
    pub const Left: HorizontalAlignment = HorizontalAlignment::Absolute(-1.0);
    pub const Right: HorizontalAlignment = HorizontalAlignment::Absolute(1.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alignments_are_written_as_compose_writes_them() {
        assert_eq!(format!("{:?}", Alignment::Start), "Horizontal(bias=-1.0)");
        assert_eq!(format!("{:?}", Alignment::CenterHorizontally), "Horizontal(bias=0.0)");
        assert_eq!(format!("{:?}", AbsoluteAlignment::Right), "Horizontal(bias=1.0)");
        assert_eq!(format!("{:?}", Alignment::Bottom), "Vertical(bias=1.0)");
        assert_eq!(format!("{:?}", BiasAlignment::vertical(0.25)), "Vertical(bias=0.25)");
        assert_eq!(format!("{:?}", Alignment::TopStart), "BiasAlignment(horizontalBias=-1.0, verticalBias=-1.0)");
        assert_eq!(
            format!("{:?}", AbsoluteAlignment::BottomRight),
            "BiasAbsoluteAlignment(horizontalBias=1.0, verticalBias=1.0)"
        );
        assert_eq!(
            format!("{:?}", BiasAlignment::new(0.5, -0.0)),
            "BiasAlignment(horizontalBias=0.5, verticalBias=-0.0)"
        );
        // A float's Kotlin text: its shortest digits, with an exponent outside 10⁻³..10⁷.
        assert_eq!(
            Alignment::from(BiasAlignment::new(1e-4, 0.1)).kt_to_string(),
            "BiasAlignment(horizontalBias=1.0E-4, verticalBias=0.1)"
        );
        assert_eq!(format!("{:?}", Alignment::custom(|_, _, _| IntOffset::new(0, 0))), "Alignment(custom)");
        assert_eq!(format!("{:?}", HorizontalAlignment::custom(|_, _, _| 0)), "Horizontal(custom)");
        assert_eq!(format!("{:?}", VerticalAlignment::custom(|_, _| 0)), "Vertical(custom)");
    }
}
