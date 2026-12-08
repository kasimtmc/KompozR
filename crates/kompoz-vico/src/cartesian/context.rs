//! What measuring and drawing a cartesian chart have, and the room its layers and axes ask for.

use crate::cartesian::data::{CartesianChartModel, CartesianChartRanges};
use crate::common::{DrawingContext, MeasuringContext};
use kompoz_graphics::{Dp, Rect};
use kompoz_runtime::{KotlinProperties, named};
use kompoz_ui::draw::DrawScope;
use std::fmt;
use std::ops::{Deref, RangeInclusive};

// ---- Padding ---------------------------------------------------------------------------------------------------------

/// Room at the ends of the layers' content (Vico's `CartesianLayerPadding`), scaled with the zoom or not.
#[derive(Clone, Copy, PartialEq, Debug, Default, KotlinProperties)]
pub struct CartesianLayerPadding {
    pub scalable_start: Dp,
    pub scalable_end: Dp,
    pub unscalable_start: Dp,
    pub unscalable_end: Dp,
}

/// Layer padding (Vico's `CartesianLayerPadding`).
#[named(type)]
pub fn CartesianLayerPadding(
    #[default(Dp(0.0))] scalable_start: Dp,
    #[default(Dp(0.0))] scalable_end: Dp,
    #[default(Dp(0.0))] unscalable_start: Dp,
    #[default(Dp(0.0))] unscalable_end: Dp,
) -> CartesianLayerPadding {
    CartesianLayerPadding { scalable_start, scalable_end, unscalable_start, unscalable_end }
}

// ---- Dimensions ------------------------------------------------------------------------------------------------------

/// How far apart the x-values are and the paddings at the content's ends, px (Vico's `CartesianLayerDimensions`, and
/// its `MutableCartesianLayerDimensions`): each layer and axis makes them as large as it needs.
#[derive(Clone, Copy, PartialEq, Debug, Default, KotlinProperties)]
pub struct CartesianLayerDimensions {
    /// Between two x-values a step apart.
    pub x_spacing: f32,
    pub scalable_start_padding: f32,
    pub scalable_end_padding: f32,
    pub unscalable_start_padding: f32,
    pub unscalable_end_padding: f32,
}

impl CartesianLayerDimensions {
    pub fn start_padding(&self) -> f32 {
        self.scalable_start_padding + self.unscalable_start_padding
    }
    pub fn end_padding(&self) -> f32 {
        self.scalable_end_padding + self.unscalable_end_padding
    }
    pub fn scalable_padding(&self) -> f32 {
        self.scalable_start_padding + self.scalable_end_padding
    }
    pub fn unscalable_padding(&self) -> f32 {
        self.unscalable_start_padding + self.unscalable_end_padding
    }

    /// The content's width that the zoom scales.
    pub fn get_scalable_content_width(&self, context: &CartesianMeasuringContext) -> f32 {
        self.x_spacing * (context.ranges.x_length() / context.ranges.x_step) as f32 + self.scalable_padding()
    }

    /// The content's width.
    pub fn get_content_width(&self, context: &CartesianMeasuringContext) -> f32 {
        self.get_scalable_content_width(context) + self.unscalable_padding()
    }

    /// Makes each as large as given where it is smaller (Vico's `ensureValuesAtLeast`).
    ///
    /// Kotlin: `ensureValuesAtLeast(xSpacing: Float = 0f, scalableStartPadding: Float = 0f, scalableEndPadding: Float = 0f, unscalableStartPadding: Float = 0f, unscalableEndPadding: Float = 0f)`
    pub fn ensure_values_at_least(
        &mut self,
        x_spacing: f32,
        scalable_start_padding: f32,
        scalable_end_padding: f32,
        unscalable_start_padding: f32,
        unscalable_end_padding: f32,
    ) {
        self.x_spacing = self.x_spacing.max(x_spacing);
        self.scalable_start_padding = self.scalable_start_padding.max(scalable_start_padding);
        self.scalable_end_padding = self.scalable_end_padding.max(scalable_end_padding);
        self.unscalable_start_padding = self.unscalable_start_padding.max(unscalable_start_padding);
        self.unscalable_end_padding = self.unscalable_end_padding.max(unscalable_end_padding);
    }

    /// Scaled by `zoom`.
    pub(crate) fn zoomed(mut self, zoom: f32) -> CartesianLayerDimensions {
        self.x_spacing *= zoom;
        self.scalable_start_padding *= zoom;
        self.scalable_end_padding *= zoom;
        self
    }
}

// ---- Margins ---------------------------------------------------------------------------------------------------------

/// Room around the layers, px (Vico's `CartesianLayerMargins`): the axes', the lines' at the edges.
#[derive(Clone, Copy, PartialEq, Debug, Default, KotlinProperties)]
pub struct CartesianLayerMargins {
    pub start: f32,
    pub top: f32,
    pub end: f32,
    pub bottom: f32,
}

impl CartesianLayerMargins {
    pub fn horizontal(&self) -> f32 {
        self.start + self.end
    }
    pub fn vertical(&self) -> f32 {
        self.top + self.bottom
    }
    pub fn get_left(&self, is_ltr: bool) -> f32 {
        if is_ltr { self.start } else { self.end }
    }
    pub fn get_right(&self, is_ltr: bool) -> f32 {
        if is_ltr { self.end } else { self.start }
    }

    /// Makes each as large as given where it is smaller (Vico's `ensureValuesAtLeast`).
    ///
    /// Kotlin: `ensureValuesAtLeast(start: Float = 0f, top: Float = 0f, end: Float = 0f, bottom: Float = 0f)`
    pub fn ensure_values_at_least(&mut self, start: f32, top: f32, end: f32, bottom: f32) {
        self.start = self.start.max(start);
        self.top = self.top.max(top);
        self.end = self.end.max(end);
        self.bottom = self.bottom.max(bottom);
    }
}

// ---- Contexts --------------------------------------------------------------------------------------------------------

/// What measuring a cartesian chart has (Vico's `CartesianMeasuringContext`): its data, the values drawn, and the
/// [`MeasuringContext`]'s members.
#[derive(Clone)]
pub struct CartesianMeasuringContext {
    pub(crate) measuring: MeasuringContext,
    pub(crate) model: CartesianChartModel,
    pub(crate) ranges: CartesianChartRanges,
    pub(crate) scroll_enabled: bool,
    pub(crate) zoom_enabled: bool,
    pub(crate) layer_padding: CartesianLayerPadding,
}

impl CartesianMeasuringContext {
    pub fn model(&self) -> CartesianChartModel {
        self.model.clone()
    }
    pub fn ranges(&self) -> CartesianChartRanges {
        self.ranges.clone()
    }
    /// Whether the chart scrolls: not yet, its content fits its width.
    pub fn scroll_enabled(&self) -> bool {
        self.scroll_enabled
    }
    /// Whether the user zooms the chart: not yet.
    pub fn zoom_enabled(&self) -> bool {
        self.zoom_enabled
    }
    pub fn layer_padding(&self) -> CartesianLayerPadding {
        self.layer_padding
    }

    /// The x-values from one end of the content to the other, its paddings in (Vico's `getFullXRange`).
    pub fn get_full_x_range(&self, layer_dimensions: &CartesianLayerDimensions) -> RangeInclusive<f64> {
        let (d, r) = (layer_dimensions, &self.ranges);
        let of = |px: f32| if px == 0.0 { 0.0 } else { f64::from(px / d.x_spacing) * r.x_step };
        r.min_x - of(d.start_padding())..=r.max_x + of(d.end_padding())
    }
}

impl Deref for CartesianMeasuringContext {
    type Target = MeasuringContext;
    fn deref(&self) -> &MeasuringContext {
        &self.measuring
    }
}

impl fmt::Debug for CartesianMeasuringContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CartesianMeasuringContext({:?})", self.ranges)
    }
}

/// What drawing one has (Vico's `CartesianDrawingContext`): where the layers are, the dimensions as zoomed, the
/// scroll, and the [`CartesianMeasuringContext`]'s members.
pub struct CartesianDrawingContext<'a, 'b> {
    pub(crate) measuring: &'a CartesianMeasuringContext,
    pub(crate) scope: &'a mut DrawScope<'b>,
    pub(crate) layer_bounds: Rect,
    pub(crate) layer_dimensions: CartesianLayerDimensions,
    pub(crate) scroll: f32,
    pub(crate) zoom: f32,
}

impl<'b> CartesianDrawingContext<'_, 'b> {
    /// The layers' area, px on the canvas.
    pub fn layer_bounds(&self) -> Rect {
        self.layer_bounds
    }
    pub fn layer_dimensions(&self) -> CartesianLayerDimensions {
        self.layer_dimensions
    }
    pub fn scroll(&self) -> f32 {
        self.scroll
    }
    pub fn zoom(&self) -> f32 {
        self.zoom
    }
    /// What it draws into (Vico's `mutableDrawScope`).
    pub fn draw_scope(&mut self) -> &mut DrawScope<'b> {
        self.scope
    }
    /// The context components draw with.
    pub fn drawing(&mut self) -> DrawingContext<'_, 'b> {
        DrawingContext { measuring: &self.measuring.measuring, scope: &mut *self.scope }
    }

    /// The x-values in view (Vico's `getVisibleXRange`).
    pub fn get_visible_x_range(&self) -> RangeInclusive<f64> {
        let full = self.get_full_x_range(&self.layer_dimensions);
        if !self.scroll_enabled {
            // (all of it, its very ends: not what rounding makes of them)
            return full;
        }
        let of = |px: f32| f64::from(px / self.layer_dimensions.x_spacing) * self.ranges.x_step;
        let start = full.start() + of(self.sign() * self.scroll);
        start..=start + of(self.layer_bounds.width())
    }

    /// Where the first x-value is on the canvas.
    pub(crate) fn content_start(&self) -> f32 {
        let edge = if self.is_ltr() { self.layer_bounds.left } else { self.layer_bounds.right };
        edge + self.sign() * self.layer_dimensions.start_padding() - self.scroll
    }

    /// Where `x` is, from [`content_start`](Self::content_start).
    pub(crate) fn x_offset(&self, x: f64) -> f32 {
        self.sign() * self.layer_dimensions.x_spacing * ((x - self.ranges.min_x) / self.ranges.x_step) as f32
    }
}

impl Deref for CartesianDrawingContext<'_, '_> {
    type Target = CartesianMeasuringContext;
    fn deref(&self) -> &CartesianMeasuringContext {
        self.measuring
    }
}
