//! How a line goes from one point to the next.

use crate::cartesian::context::CartesianDrawingContext;
use crate::common::{SameValue, interface_eq};
use kompoz_graphics::{Offset, Path};
use kompoz_runtime::named;
use std::ops::RangeInclusive;
use std::rc::Rc;

/// How a line joins its points (Vico's `LineCartesianLayer.Interpolator`): straight ([`SharpInterpolator`]), curved
/// ([`cubic_interpolator`], [`catmull_rom_interpolator`]), or an app's own. A line with gaps is joined in parts.
///
/// Kotlin: `LineCartesianLayer.Interpolator`
pub trait LineInterpolator {
    /// Adds the line to `path`: from the first of `visible_index_range`'s `points` to its last.
    fn interpolate(
        &self,
        context: &CartesianDrawingContext<'_, '_>,
        path: &mut Path,
        points: &[Offset],
        visible_index_range: RangeInclusive<i32>,
    );
    /// The y-values the line of `y` reaches: their own, unless it goes past them.
    fn get_y_range(&self, y: &[f64]) -> RangeInclusive<f64> {
        own_range(y)
    }
    /// How many points beyond those in view it needs; `None`: all.
    fn visible_padding(&self) -> Option<i32> {
        Some(0)
    }
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(LineInterpolator);

fn own_range(y: &[f64]) -> RangeInclusive<f64> {
    y.iter().copied().fold(f64::INFINITY, f64::min)..=y.iter().copied().fold(f64::NEG_INFINITY, f64::max)
}

fn indices(range: RangeInclusive<i32>) -> RangeInclusive<usize> {
    if range.is_empty() { RangeInclusive::new(1, 0) } else { *range.start() as usize..=*range.end() as usize }
}

/// Straight lines (Vico's `LineCartesianLayer.Interpolator.Sharp`, the default).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SharpInterpolator;

impl LineInterpolator for SharpInterpolator {
    fn interpolate(
        &self,
        _: &CartesianDrawingContext<'_, '_>,
        path: &mut Path,
        points: &[Offset],
        visible_index_range: RangeInclusive<i32>,
    ) {
        let visible = &points[indices(visible_index_range)];
        for (i, p) in visible.iter().enumerate() {
            if i == 0 {
                path.move_to(p.x, p.y);
            } else {
                path.line_to(p.x, p.y);
            }
        }
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

impl dyn LineInterpolator {
    pub const Sharp: SharpInterpolator = SharpInterpolator;
}

#[derive(PartialEq)]
struct CubicInterpolator {
    curvature: f32,
}

impl LineInterpolator for CubicInterpolator {
    fn interpolate(
        &self,
        context: &CartesianDrawingContext<'_, '_>,
        path: &mut Path,
        points: &[Offset],
        visible_index_range: RangeInclusive<i32>,
    ) {
        // (the less steep a part is, the less curved)
        const Y_MULTIPLIER: f32 = 4.0;
        let height = context.layer_bounds.height();
        let visible = &points[indices(visible_index_range)];
        let Some(first) = visible.first() else { return };
        path.move_to(first.x, first.y);
        for pair in visible.windows(2) {
            let (p, q) = (pair[0], pair[1]);
            let dx = (Y_MULTIPLIER * (q.y - p.y).abs() / height).min(1.0) * self.curvature * (q.x - p.x);
            path.cubic_to(p.x + dx, p.y, q.x - dx, q.y, q.x, q.y);
        }
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// Cubic Béziers, level at the points (Vico's `LineCartesianLayer.Interpolator.cubic`): never past the values.
/// `curvature` is over 0 and at most 1.
///
/// Kotlin: `LineCartesianLayer.Interpolator.cubic(curvature: Float = 0.5f)`
#[named]
pub fn cubic_interpolator(#[default(0.5)] curvature: f32) -> Rc<dyn LineInterpolator> {
    assert!(curvature > 0.0 && curvature <= 1.0, "kompoz: Interpolator.cubic: `curvature` must be in (0, 1]");
    Rc::new(CubicInterpolator { curvature })
}

#[derive(PartialEq)]
struct CatmullRomInterpolator {
    alpha: f32,
}

/// The y-values a cubic Bézier turns at between its ends.
fn bezier_extrema([a, b, c, d]: [f64; 4]) -> impl Iterator<Item = f64> {
    let at = move |t: f64| {
        let u = 1.0 - t;
        u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
    };
    let (qa, qb, qc) = (d - 3.0 * c + 3.0 * b - a, 2.0 * a - 4.0 * b + 2.0 * c, b - a);
    // (a root that isn't one is NaN or infinite, out of 0..1)
    let roots = if qa == 0.0 {
        [-qc / qb, f64::NAN]
    } else {
        let root = (qb * qb - 4.0 * qa * qc).sqrt();
        [(-qb + root) / (2.0 * qa), (-qb - root) / (2.0 * qa)]
    };
    roots.into_iter().filter(|t| *t > 0.0 && *t < 1.0).map(at)
}

impl CatmullRomInterpolator {
    fn scale(&self) -> f32 {
        (1.0 - self.alpha) / 6.0
    }
}

impl LineInterpolator for CatmullRomInterpolator {
    fn interpolate(
        &self,
        _: &CartesianDrawingContext<'_, '_>,
        path: &mut Path,
        points: &[Offset],
        visible_index_range: RangeInclusive<i32>,
    ) {
        let visible = indices(visible_index_range);
        if visible.is_empty() {
            return;
        }
        let (scale, last) = (self.scale(), points.len() - 1);
        let first = points[*visible.start()];
        path.move_to(first.x, first.y);
        for i in visible.start() + 1..=*visible.end() {
            let (before, p, q, after) =
                (points[i.saturating_sub(2)], points[i - 1], points[i], points[(i + 1).min(last)]);
            // (never back over an x)
            let (min, max) = (p.x.min(q.x), p.x.max(q.x));
            path.cubic_to(
                (p.x + scale * (q.x - before.x)).clamp(min, max),
                p.y + scale * (q.y - before.y),
                (q.x - scale * (after.x - p.x)).clamp(min, max),
                q.y - scale * (after.y - p.y),
                q.x,
                q.y,
            );
        }
    }
    fn get_y_range(&self, y: &[f64]) -> RangeInclusive<f64> {
        let (mut min, mut max) = own_range(y).into_inner();
        let scale = f64::from(self.scale());
        for i in 1..y.len() {
            let (before, p, q, after) = (y[i.saturating_sub(2)], y[i - 1], y[i], y[(i + 1).min(y.len() - 1)]);
            for e in bezier_extrema([p, p + scale * (q - before), q - scale * (after - p), q]) {
                (min, max) = (min.min(e), max.max(e));
            }
        }
        min..=max
    }
    fn visible_padding(&self) -> Option<i32> {
        Some(1)
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// A Catmull-Rom spline (Vico's `LineCartesianLayer.Interpolator.catmullRom`): smooth, a little past the values where
/// they turn. `alpha`, from 0 to under 1, straightens it.
///
/// Kotlin: `LineCartesianLayer.Interpolator.catmullRom(alpha: Float = 0f)`
#[named]
pub fn catmull_rom_interpolator(#[default(0.0)] alpha: f32) -> Rc<dyn LineInterpolator> {
    assert!((0.0..1.0).contains(&alpha), "kompoz: Interpolator.catmullRom: `alpha` must be in [0, 1)");
    Rc::new(CatmullRomInterpolator { alpha })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spline_goes_past_its_values() {
        let spline = catmull_rom_interpolator();
        let (min, max) = spline.get_y_range(&[0.0, 10.0, 10.0, 0.0]).into_inner();
        assert!(min == 0.0 && max > 10.5 && max < 12.0, "{min} {max}");
        assert_eq!(spline.get_y_range(&[4.0, 4.0, 4.0]), 4.0..=4.0);
        assert_eq!(cubic_interpolator().get_y_range(&[0.0, 10.0, 10.0, 0.0]), 0.0..=10.0);
        assert!(*catmull_rom_interpolator() == *spline && *cubic_interpolator() != *spline);
    }
}
