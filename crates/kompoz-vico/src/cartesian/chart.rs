//! The chart: its layers between its axes, laid out and drawn.

use crate::cartesian::axis::{AxisFrame, AxisPositionHorizontal, AxisPositionVertical, HorizontalAxis, VerticalAxis};
use crate::cartesian::context::{
    CartesianDrawingContext, CartesianLayerDimensions, CartesianLayerMargins, CartesianLayerPadding,
    CartesianMeasuringContext,
};
use crate::cartesian::data::{CartesianChartModel, CartesianChartRanges, CartesianLayerModel};
use crate::cartesian::layer::CartesianLayer;
use crate::common::{ExtraLambda, ExtraStore, Lambda, extra_lambda, remember_equal};
use kompoz_graphics::{Rect, Size};
use kompoz_runtime::kompozable;
use kompoz_ui::draw::DrawScope;
use std::any::Any;
use std::rc::Rc;

/// A chart (Vico's `CartesianChart`): its layers, drawn in order, and its axes. [`remember_cartesian_chart`]; a
/// [`CartesianChartHost`](crate::CartesianChartHost) shows it with data. Cloning is cheap.
#[derive(Clone, Debug)]
pub struct CartesianChart {
    parts: Rc<ChartParts>,
}

#[derive(PartialEq, Debug)]
struct ChartParts {
    layers: Vec<Rc<dyn CartesianLayer>>,
    start_axis: Option<VerticalAxis>,
    top_axis: Option<HorizontalAxis>,
    end_axis: Option<VerticalAxis>,
    bottom_axis: Option<HorizontalAxis>,
    layer_padding: ExtraLambda<CartesianLayerPadding>,
    get_x_step: Lambda<dyn Fn(&CartesianChartModel, f64, f64) -> f64>,
}

impl PartialEq for CartesianChart {
    fn eq(&self, o: &Self) -> bool {
        Rc::ptr_eq(&self.parts, &o.parts) || self.parts == o.parts
    }
}

/// What a chart's layers and axes ask for, before its size is known.
#[derive(Default)]
struct Measured {
    dimensions: CartesianLayerDimensions,
    margins: CartesianLayerMargins,
    start: AxisFrame,
    top: AxisFrame,
    end: AxisFrame,
    bottom: AxisFrame,
}

impl CartesianChart {
    pub fn layers(&self) -> Vec<Rc<dyn CartesianLayer>> {
        self.parts.layers.clone()
    }
    pub fn start_axis(&self) -> Option<VerticalAxis> {
        self.parts.start_axis.clone()
    }
    pub fn top_axis(&self) -> Option<HorizontalAxis> {
        self.parts.top_axis.clone()
    }
    pub fn end_axis(&self) -> Option<VerticalAxis> {
        self.parts.end_axis.clone()
    }
    pub fn bottom_axis(&self) -> Option<HorizontalAxis> {
        self.parts.bottom_axis.clone()
    }

    pub(crate) fn layer_padding(&self, extra_store: &ExtraStore) -> CartesianLayerPadding {
        (self.parts.layer_padding.f)(extra_store)
    }

    /// Each layer with its model: the first one of its kind that no layer before it took.
    fn layers_with_models<'a>(
        &'a self,
        model: &'a CartesianChartModel,
    ) -> Vec<(&'a dyn CartesianLayer, &'a dyn CartesianLayerModel)> {
        let mut models: Vec<&dyn CartesianLayerModel> = model.models().iter().map(|m| &**m).collect();
        let mut with = Vec::new();
        for layer in &self.parts.layers {
            if let Some(i) = models.iter().position(|m| layer.accepts(*m)) {
                with.push((&**layer, models.remove(i)));
            }
        }
        with
    }

    /// The values it draws of `model`.
    #[track_caller]
    pub(crate) fn ranges(&self, model: &CartesianChartModel) -> CartesianChartRanges {
        let mut ranges = CartesianChartRanges::default();
        for (layer, model) in self.layers_with_models(model) {
            layer.update_chart_ranges(&mut ranges, model);
        }
        ranges.x_step = (self.parts.get_x_step.f)(model, ranges.min_x, ranges.max_x);
        assert!(
            ranges.x_step > 0.0 && ranges.x_step.is_finite(),
            "kompoz: rememberCartesianChart: `getXStep` must return a positive value"
        );
        ranges
    }

    fn measure(&self, context: &CartesianMeasuringContext) -> Measured {
        let mut m = Measured::default();
        let layers = self.layers_with_models(&context.model);
        for (layer, model) in &layers {
            layer.update_dimensions(context, &mut m.dimensions, *model);
        }
        // (however little apart: the x-values have places of their own)
        m.dimensions.ensure_values_at_least(1.0, 0.0, 0.0, 0.0, 0.0);
        let horizontal = [(&self.parts.top_axis, &mut m.top), (&self.parts.bottom_axis, &mut m.bottom)];
        for axis in horizontal.iter().filter_map(|(axis, _)| axis.as_ref()) {
            axis.update_layer_dimensions(context, &mut m.dimensions);
        }
        for (layer, model) in &layers {
            layer.update_layer_margins(context, &mut m.margins, &m.dimensions, *model);
        }
        for (axis, frame) in [(&self.parts.start_axis, &mut m.start), (&self.parts.end_axis, &mut m.end)] {
            if let Some(axis) = axis {
                axis.update_layer_margins(context, frame, &mut m.margins);
            }
        }
        for (axis, frame) in horizontal {
            if let Some(axis) = axis {
                axis.update_layer_margins(context, frame, &mut m.margins, &m.dimensions);
            }
        }
        m
    }

    fn measure_horizontal(&self, context: &CartesianMeasuringContext, m: &mut Measured, canvas_height: f32) {
        let height = (canvas_height - m.margins.vertical()).max(0.0);
        for (axis, frame) in [(&self.parts.start_axis, &mut m.start), (&self.parts.end_axis, &mut m.end)] {
            if let Some(axis) = axis {
                axis.update_horizontal_layer_margins(context, frame, &mut m.margins, height);
            }
        }
    }

    /// The height its axes and lines need besides the layers' area.
    pub(crate) fn vertical_extras(&self, context: &CartesianMeasuringContext) -> f32 {
        self.measure(context).margins.vertical()
    }

    /// The width of its content as it would be scrolled, its axes' in.
    pub(crate) fn natural_width(&self, context: &CartesianMeasuringContext) -> f32 {
        let mut m = self.measure(context);
        self.measure_horizontal(context, &mut m, context.canvas_size.height);
        m.dimensions.get_content_width(context) + m.margins.horizontal()
    }

    /// Lays it out on the canvas and draws it, its content as wide as the layers' area.
    pub(crate) fn draw(&self, context: &CartesianMeasuringContext, scope: &mut DrawScope<'_>) {
        let mut m = self.measure(context);
        let Size { width, height, .. } = context.canvas_size;
        self.measure_horizontal(context, &mut m, height);
        let ltr = context.is_ltr();
        let layer = Rect {
            left: m.margins.get_left(ltr),
            top: m.margins.top,
            right: width - m.margins.get_right(ltr),
            bottom: height - m.margins.bottom,
        };
        if layer.is_empty() {
            return;
        }
        self.place_axes(&mut m, layer, context.canvas_size, ltr);
        let scalable = m.dimensions.get_scalable_content_width(context);
        let zoom = if scalable > 0.0 {
            // (no room but for the labels' paddings: a pixel's worth)
            (layer.width() - m.dimensions.unscalable_padding()).max(1.0) / scalable
        } else {
            1.0
        };
        let mut context = CartesianDrawingContext {
            measuring: context,
            scope,
            layer_bounds: layer,
            layer_dimensions: m.dimensions.zoomed(zoom),
            scroll: 0.0,
            zoom,
        };
        self.draw_parts(&mut context, &m);
    }

    /// Each axis beside the layers' area, and kept off the others.
    fn place_axes(&self, m: &mut Measured, layer: Rect, canvas: Size, ltr: bool) {
        let left = Rect { left: 0.0, right: layer.left, ..layer };
        let right = Rect { left: layer.right, right: canvas.width, ..layer };
        (m.start.bounds, m.end.bounds) = if ltr { (left, right) } else { (right, left) };
        m.top.bounds = Rect { top: 0.0, bottom: layer.top, ..layer };
        m.bottom.bounds = Rect { top: layer.bottom, bottom: canvas.height, ..layer };
        let there = [
            self.parts.start_axis.is_some(),
            self.parts.top_axis.is_some(),
            self.parts.end_axis.is_some(),
            self.parts.bottom_axis.is_some(),
        ];
        let frames = [&mut m.start, &mut m.top, &mut m.end, &mut m.bottom];
        let bounds = frames.each_ref().map(|f| f.bounds);
        for (i, frame) in frames.into_iter().enumerate() {
            frame.restricted = (0..4).filter(|&o| o != i && there[o]).map(|o| bounds[o]).collect();
        }
    }

    fn draw_parts(&self, context: &mut CartesianDrawingContext<'_, '_>, m: &Measured) {
        let vertical: Vec<(&VerticalAxis, &AxisFrame)> =
            [(&self.parts.start_axis, &m.start), (&self.parts.end_axis, &m.end)]
                .into_iter()
                .filter_map(|(axis, frame)| axis.as_ref().map(|a| (a, frame)))
                .collect();
        let horizontal: Vec<(&HorizontalAxis, &AxisFrame)> =
            [(&self.parts.top_axis, &m.top), (&self.parts.bottom_axis, &m.bottom)]
                .into_iter()
                .filter_map(|(axis, frame)| axis.as_ref().map(|a| (a, frame)))
                .collect();
        let lines: Vec<Rect> = vertical.iter().map(|(axis, frame)| axis.line_bounds(context, frame)).collect();
        for (axis, frame) in &vertical {
            axis.draw_under_layers(context, frame);
        }
        for (axis, frame) in &horizontal {
            axis.draw_under_layers(context, frame, &lines);
        }
        for (layer, model) in self.layers_with_models(&context.measuring.model) {
            layer.draw(context, model);
        }
        for (axis, frame) in &vertical {
            axis.draw_over_layers(context, frame);
        }
        for (axis, frame) in &horizontal {
            axis.draw_over_layers(context, frame, &lines);
        }
    }
}

/// A chart remembered for its values (Vico's `rememberCartesianChart`): `layers` over one another, each the data of its
/// kind; the axes it has; `layer_padding` at the content's ends; `get_x_step(model, min_x, max_x)`, how far apart the
/// x-values are (the greatest common divisor of the differences between the data's, by default).
///
/// Kotlin: `rememberCartesianChart(vararg layers: CartesianLayer, startAxis: VerticalAxis? = null, topAxis: HorizontalAxis? = null, endAxis: VerticalAxis? = null, bottomAxis: HorizontalAxis? = null, layerPadding: (ExtraStore) -> CartesianLayerPadding = { CartesianLayerPadding() }, getXStep: (CartesianChartModel, Double, Double) -> Double = …)`
#[kompozable]
pub fn remember_cartesian_chart(
    layers: Vec<Rc<dyn CartesianLayer>>,
    #[default(None)] start_axis: Option<VerticalAxis>,
    #[default(None)] top_axis: Option<HorizontalAxis>,
    #[default(None)] end_axis: Option<VerticalAxis>,
    #[default(None)] bottom_axis: Option<HorizontalAxis>,
    #[default(|_: &ExtraStore| CartesianLayerPadding::default())] layer_padding: impl Fn(
        &ExtraStore,
    ) -> CartesianLayerPadding
    + 'static,
    #[default(|model: &CartesianChartModel, min_x: f64, _: f64| CartesianChartRanges::default_x_step(model, min_x))]
    get_x_step: impl Fn(&CartesianChartModel, f64, f64) -> f64 + 'static,
) -> CartesianChart {
    let vertical = |axis: &Option<VerticalAxis>, position, what| {
        assert!(axis.as_ref().is_none_or(|a| a.position == position), "kompoz: rememberCartesianChart: {what}");
    };
    vertical(&start_axis, AxisPositionVertical::Start, "startAxis is a VerticalAxis.rememberStart");
    vertical(&end_axis, AxisPositionVertical::End, "endAxis is a VerticalAxis.rememberEnd");
    let horizontal = |axis: &Option<HorizontalAxis>, position, what| {
        assert!(axis.as_ref().is_none_or(|a| a.position == position), "kompoz: rememberCartesianChart: {what}");
    };
    horizontal(&top_axis, AxisPositionHorizontal::Top, "topAxis is a HorizontalAxis.rememberTop");
    horizontal(&bottom_axis, AxisPositionHorizontal::Bottom, "bottomAxis is a HorizontalAxis.rememberBottom");
    remember_equal(CartesianChart {
        parts: Rc::new(ChartParts {
            layers,
            start_axis,
            top_axis,
            end_axis,
            bottom_axis,
            layer_padding: extra_lambda(layer_padding),
            get_x_step: x_step_lambda(get_x_step),
        }),
    })
}

fn x_step_lambda<F: Fn(&CartesianChartModel, f64, f64) -> f64 + 'static>(
    f: F,
) -> Lambda<dyn Fn(&CartesianChartModel, f64, f64) -> f64> {
    let pointer = (&f as &dyn Any).downcast_ref::<fn(&CartesianChartModel, f64, f64) -> f64>().map(|f| *f as usize);
    Lambda::new::<F>(Rc::new(f), pointer)
}
