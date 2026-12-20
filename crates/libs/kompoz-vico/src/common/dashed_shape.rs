use kompoz_graphics::{Density, Dp, LayoutDirection, Offset, Outline, Path, RectangleShape, Shape, Size};
use kompoz_runtime::{KotlinProperties, named};
use std::sync::Arc;

/// How a [`DashedShape`]'s dashes fit its length (Vico's `DashedShape.FitStrategy`).
///
/// Kotlin: `DashedShape.FitStrategy`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DashedShapeFitStrategy {
    /// Dashes and gaps resized together, a whole dash at each end.
    Resize,
    /// Dashes and gaps as given, the last one cut where the length ends.
    Fixed,
}

/// A shape cut into dashes along its longer side (Vico's `DashedShape`): the axes' guidelines by default.
#[derive(Clone, Debug, KotlinProperties)]
pub struct DashedShape {
    pub shape: Arc<dyn Shape>,
    pub dash_length: Dp,
    pub gap_length: Dp,
    pub fit_strategy: DashedShapeFitStrategy,
}

impl PartialEq for DashedShape {
    fn eq(&self, o: &Self) -> bool {
        *self.shape == *o.shape
            && self.dash_length == o.dash_length
            && self.gap_length == o.gap_length
            && self.fit_strategy == o.fit_strategy
    }
}

/// A dashed shape (Vico's `DashedShape`): each dash a `shape`.
#[named(type)]
pub fn DashedShape(
    #[default(Arc::new(RectangleShape))] shape: Arc<dyn Shape>,
    #[default(Dp(4.0))] dash_length: Dp,
    #[default(Dp(2.0))] gap_length: Dp,
    #[default(DashedShapeFitStrategy::Resize)] fit_strategy: DashedShapeFitStrategy,
) -> DashedShape {
    DashedShape { shape, dash_length, gap_length, fit_strategy }
}

impl DashedShape {
    /// The dash and the gap used along `length` px.
    fn lengths(&self, length: f32, density: &Density) -> (f32, f32) {
        let (dash, gap) = (density.to_px(self.dash_length), density.to_px(self.gap_length));
        let both = dash + gap;
        if both <= 0.0 {
            return (length, 0.0);
        }
        match self.fit_strategy {
            DashedShapeFitStrategy::Fixed => (dash, gap),
            DashedShapeFitStrategy::Resize if length < both => (length, 0.0),
            DashedShapeFitStrategy::Resize => {
                let ratio = length / (dash + (length / both).ceil() * both);
                (dash * ratio, gap * ratio)
            }
        }
    }
}

impl Shape for DashedShape {
    fn create_outline(&self, size: Size, layout_direction: LayoutDirection, density: &Density) -> Outline {
        let mut path = Path::new();
        let horizontal = size.width > size.height;
        let length = if horizontal { size.width } else { size.height };
        let (dash, gap) = self.lengths(length, density);
        let mut at = 0.0;
        // (what rounding leaves at the end isn't a dash)
        while length - at > 1e-3 {
            let drawn = dash.min(length - at);
            let (piece, offset) = if horizontal {
                (Size::new(drawn, size.height), Offset::new(at, 0.0))
            } else {
                (Size::new(size.width, drawn), Offset::new(0.0, at))
            };
            if piece.width > 0.0 && piece.height > 0.0 {
                let mut one = Path::new();
                one.add_outline(&self.shape.create_outline(piece, layout_direction, density));
                path.add_path(&one, offset);
            }
            at += dash + gap;
        }
        Outline::Generic(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashes_end_with_a_dash() {
        let shape = DashedShape();
        let (dash, gap) = shape.lengths(100.0, &Density::new(1.0, 1.0));
        // (17 dashes and gaps, and a dash)
        assert!((dash * 18.0 + gap * 17.0 - 100.0).abs() < 1e-3, "{dash} {gap}");
        assert_eq!(shape.lengths(5.0, &Density::new(1.0, 1.0)), (5.0, 0.0));
        let Outline::Generic(path) =
            shape.create_outline(Size::new(100.0, 1.0), LayoutDirection::Ltr, &Density::new(1.0, 1.0))
        else {
            panic!("a path")
        };
        let bounds = path.get_bounds();
        assert!((bounds.right - 100.0).abs() < 1e-2 && bounds.left == 0.0, "{bounds:?}");
    }
}
