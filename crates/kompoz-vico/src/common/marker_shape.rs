//! A shape with a tick (Vico's `MarkerCornerBasedShape`): a marker's label pointing at its values.

use kompoz_graphics::{CornerBasedShape, Density, Dp, LayoutDirection, Outline, Path, PathOperation, Shape, Size};
use kompoz_runtime::named;
use std::fmt;
use std::sync::Mutex;

/// Which side of the shape its tick is on (Vico's `MarkerCornerBasedShape.MarkerTickPosition`).
///
/// Kotlin: `MarkerCornerBasedShape.MarkerTickPosition`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MarkerTickPosition {
    Top,
    Bottom,
}

/// `base` with a tick `tick_size` long on one side (Vico's `MarkerCornerBasedShape`): a
/// [`DefaultCartesianMarker`](crate::DefaultCartesianMarker)'s label in a shape component of it points at the values,
/// the tick at `tick_x` from its middle, on the side `tick_position` says (the marker sets both as it draws).
pub struct MarkerCornerBasedShape {
    pub base: CornerBasedShape,
    pub tick_size: Dp,
    tick: Mutex<(Option<f32>, MarkerTickPosition)>,
}

impl PartialEq for MarkerCornerBasedShape {
    fn eq(&self, o: &Self) -> bool {
        self.base == o.base && self.tick_size == o.tick_size
    }
}

impl fmt::Debug for MarkerCornerBasedShape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "MarkerCornerBasedShape({:?}, {:?})", self.base, self.tick_size)
    }
}

/// A marker's shape.
///
/// Kotlin: `MarkerCornerBasedShape(base: CornerBasedShape, tickSize: Dp = 6.dp)`
#[named(type)]
pub fn MarkerCornerBasedShape(
    base: impl Into<CornerBasedShape>,
    #[default(Dp(6.0))] tick_size: Dp,
) -> MarkerCornerBasedShape {
    MarkerCornerBasedShape { base: base.into(), tick_size, tick: Mutex::new((None, MarkerTickPosition::Bottom)) }
}

impl MarkerCornerBasedShape {
    /// Where the tick's tip is from the middle, px (none: no tick).
    pub fn tick_x(&self) -> Option<f32> {
        self.tick.lock().expect("the tick").0
    }
    pub fn set_tick_x(&self, tick_x: Option<f32>) {
        self.tick.lock().expect("the tick").0 = tick_x;
    }
    pub fn tick_position(&self) -> MarkerTickPosition {
        self.tick.lock().expect("the tick").1
    }
    pub fn set_tick_position(&self, tick_position: MarkerTickPosition) {
        self.tick.lock().expect("the tick").1 = tick_position;
    }
}

impl Shape for MarkerCornerBasedShape {
    fn create_outline(&self, size: Size, layout_direction: LayoutDirection, density: &Density) -> Outline {
        let base = self.base.create_outline(size, layout_direction, density);
        let (tick_x, position) = *self.tick.lock().expect("the tick");
        let Some(tick_x) = tick_x else { return base };
        let tip_x = size.width / 2.0 + tick_x;
        let (start, end) = match position {
            MarkerTickPosition::Top => (self.base.top_start(), self.base.top_end()),
            MarkerTickPosition::Bottom => (self.base.bottom_start(), self.base.bottom_end()),
        };
        let (left, right) = if layout_direction == LayoutDirection::Ltr { (start, end) } else { (end, start) };
        let (min_base, max_base) = (left.to_px(size, density), size.width - right.to_px(size, density));
        if min_base >= max_base {
            return base;
        }
        let tick = density.to_px(self.tick_size);
        let half = tick.min((max_base - min_base) / 2.0);
        let base_left = (tip_x - half).clamp(min_base, (max_base - 2.0 * half).max(min_base));
        let (base_y, direction) = match position {
            MarkerTickPosition::Top => (0.0, -1.0),
            MarkerTickPosition::Bottom => (size.height, 1.0),
        };
        let mut outline = Path::new();
        outline.add_outline(&base);
        let mut tick_path = Path::new();
        tick_path.move_to(base_left, base_y);
        tick_path.line_to(tip_x, base_y + direction * tick);
        tick_path.line_to(base_left + 2.0 * half, base_y);
        tick_path.close();
        let mut path = Path::new();
        path.op(&outline, &tick_path, PathOperation::Union);
        Outline::Generic(path)
    }
}
