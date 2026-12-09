//! Layers (Vico's `cartesian.layer`): lines and columns.

mod candlestick;
mod column;
mod fill;
mod interpolator;
mod line;

pub use candlestick::{
    Candle, CandleProvider, CandlestickCartesianLayer, absolute_candle_provider, absolute_relative_candle_provider,
    as_wick, remember_absolute_candle_provider, remember_absolute_relative_candle_provider,
    remember_candlestick_cartesian_layer, sharp_filled_candle, sharp_hollow_candle,
};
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
use crate::common::{ExtraStore, SameValue, interface_eq};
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
    /// Readies the animation from what it draws to `model`'s data (none: no data of its kind), the ranges
    /// `ranges` (Vico's `prepareForTransformation`): its drawing model in `extra_store` and the new data's are given
    /// to its interpolator. Nothing by default.
    fn prepare_for_transformation(
        &self,
        model: Option<&dyn CartesianLayerModel>,
        ranges: &CartesianChartRanges,
        extra_store: &mut ExtraStore,
    ) {
        let _ = (model, ranges, extra_store);
    }
    /// Puts the drawing model `fraction` of the way to the new data's in `extra_store` (Vico's `transform`).
    /// Nothing by default.
    fn transform(&self, extra_store: &mut ExtraStore, fraction: f32) {
        let _ = (extra_store, fraction);
    }
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(CartesianLayer);

/// What is drawn faded by `opacity` until the restore.
pub(crate) fn save_opacity(context: &mut CartesianDrawingContext<'_, '_>, opacity: f32) -> bool {
    if opacity >= 1.0 {
        return false;
    }
    let size = context.canvas_size;
    let paint = kompoz_ui::draw::Paint {
        color: kompoz_runtime::named_args!(kompoz_graphics::Color::Black.copy(alpha = opacity.max(0.0))),
        ..Default::default()
    };
    context.scope.canvas().save_layer(kompoz_graphics::Rect::new(0.0, 0.0, size.width, size.height), &paint);
    true
}

/// The entries (sorted by `x`) in view, and one on each side.
fn entries_in_view<E>(context: &CartesianDrawingContext<'_, '_>, entries: &[E], x: impl Fn(&E) -> f64) -> Range<usize> {
    let visible = context.get_visible_x_range();
    let first = entries.partition_point(|e| x(e) < *visible.start());
    let end = entries.partition_point(|e| x(e) <= *visible.end());
    first.saturating_sub(1)..(end + 1).min(entries.len())
}
