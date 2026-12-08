//! Layers (Vico's `cartesian.layer`): lines and columns.

mod column;
mod fill;
mod interpolator;
mod line;

pub use column::{
    ColumnCartesianLayer, ColumnProvider, GroupedStackKeyProvider, StackKeyProvider, StackedStackKeyProvider,
    remember_column_cartesian_layer, series_column_provider,
};
pub use fill::{
    AreaFill, ColorScaleScope, LineFill, color_scale_area_fill, color_scale_line_fill, double_area_fill,
    double_line_fill, single_area_fill, single_line_fill,
};
pub use interpolator::{LineInterpolator, SharpInterpolator, catmull_rom_interpolator, cubic_interpolator};
pub use line::{
    LineCartesianLayer, LineCartesianLayerLine, LineCartesianLayerPoint, LinePointProvider, LineProvider, LineStroke,
    continuous_stroke, dashed_stroke, remember_line, remember_line_cartesian_layer, series_line_provider,
    single_point_provider,
};

use crate::cartesian::context::{
    CartesianDrawingContext, CartesianLayerDimensions, CartesianLayerMargins, CartesianMeasuringContext,
};
use crate::cartesian::data::{CartesianChartRanges, CartesianLayerModel};
use crate::common::{SameValue, interface_eq};
use std::ops::Range;

/// A layer of a chart (Vico's `CartesianLayer`): [`remember_line_cartesian_layer`],
/// [`remember_column_cartesian_layer`], or an app's own. The chart gives each layer the first of its models the layer
/// [`accepts`](Self::accepts) and no layer before it took; one without a model isn't drawn.
pub trait CartesianLayer {
    /// Whether `model` is of the kind it draws.
    fn accepts(&self, model: &dyn CartesianLayerModel) -> bool;
    /// Draws its model.
    fn draw(&self, context: &mut CartesianDrawingContext<'_, '_>, model: &dyn CartesianLayerModel);
    /// How far apart its x-values are, and its paddings.
    fn update_dimensions(
        &self,
        context: &CartesianMeasuringContext,
        dimensions: &mut CartesianLayerDimensions,
        model: &dyn CartesianLayerModel,
    );
    /// The values it draws.
    fn update_chart_ranges(&self, ranges: &mut CartesianChartRanges, model: &dyn CartesianLayerModel);
    /// The room it needs around the layers.
    fn update_layer_margins(
        &self,
        context: &CartesianMeasuringContext,
        margins: &mut CartesianLayerMargins,
        dimensions: &CartesianLayerDimensions,
        model: &dyn CartesianLayerModel,
    ) {
        let _ = (context, margins, dimensions, model);
    }
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(CartesianLayer);

/// The entries (sorted by `x`) in view, and one on each side.
fn entries_in_view<E>(context: &CartesianDrawingContext<'_, '_>, entries: &[E], x: impl Fn(&E) -> f64) -> Range<usize> {
    let visible = context.get_visible_x_range();
    let first = entries.partition_point(|e| x(e) < *visible.start());
    let end = entries.partition_point(|e| x(e) <= *visible.end());
    first.saturating_sub(1)..(end + 1).min(entries.len())
}
