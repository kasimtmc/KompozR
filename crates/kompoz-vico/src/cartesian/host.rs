//! What shows a chart.

use crate::cartesian::chart::CartesianChart;
use crate::cartesian::context::CartesianMeasuringContext;
use crate::cartesian::data::{CartesianChartModel, CartesianChartModelProducer};
use crate::common::MeasuringContext;
use kompoz_foundation::layout::Box;
use kompoz_foundation::prelude::*;
use kompoz_graphics::{Dp, Size};
use kompoz_runtime::{kompozable, remember_keyed};
use kompoz_ui::layout::{Measurable, MeasureScope};
use kompoz_ui::platform::{LocalDensity, LocalLayoutDirection};
use kompoz_ui::text::remember_text_measurer;
use kompoz_ui::{Constraints, Modifier};
use std::rc::Rc;

/// The labels whose layouts are kept: a chart measures each more than once.
const TextCacheSize: usize = 128;

/// As wide as it may be, as tall as `height` says for a width where its height isn't set. `width`: where nothing
/// bounds it.
fn chart_size(
    modifier: Modifier,
    width: impl Fn() -> f32 + 'static,
    height: impl Fn(f32) -> f32 + 'static,
) -> Modifier {
    modifier.fill_max_width().layout(move |scope: &MeasureScope, measurable: &dyn Measurable, c: Constraints| {
        let w = if c.has_bounded_width() { c.max_width } else { c.constrain_width(width().ceil() as i32) };
        let h = if c.has_fixed_height() { c.max_height } else { c.constrain_height(height(w as f32).ceil() as i32) };
        let placeable = measurable.measure(Constraints::fixed(w, h));
        scope.layout(w, h, move |p| p.place(&placeable, 0, 0))
    })
}

/// Shows `chart` with the data of `model_producer` (Vico's `CartesianChartHost`): as wide as it may be, its layers
/// `chart_area_height` tall and its axes besides, or as tall as its modifier says; `placeholder` until there is data.
/// The chart's content is as wide as it is: it doesn't scroll.
#[kompozable]
pub fn CartesianChartHost(
    chart: CartesianChart,
    model_producer: CartesianChartModelProducer,
    #[default(Modifier)] modifier: Modifier,
    #[default(Dp(200.0))] chart_area_height: Dp,
    #[default(|| {})] placeholder: impl Fn() + 'static,
) {
    if let Some(model) = model_producer.model() {
        CartesianChartHostOfModel(chart, model, modifier, chart_area_height);
    } else {
        let height = LocalDensity.current().to_px(chart_area_height);
        Box(chart_size(modifier, || 0.0, move |_| height), || placeholder());
    }
}

/// Shows `chart` with `model` (Vico's other `CartesianChartHost`): data that doesn't change, a preview's.
///
/// Kotlin: `CartesianChartHost(chart: CartesianChart, model: CartesianChartModel, modifier: Modifier = Modifier, chartAreaHeight: Dp = 200.dp)`
#[kompozable]
pub fn CartesianChartHostOfModel(
    chart: CartesianChart,
    model: CartesianChartModel,
    #[default(Modifier)] modifier: Modifier,
    #[default(Dp(200.0))] chart_area_height: Dp,
) {
    let text_measurer = remember_text_measurer(TextCacheSize);
    let (density, layout_direction) = (LocalDensity.current(), LocalLayoutDirection.current());
    let area_height = density.to_px(chart_area_height);
    let ranges = {
        let (chart, model) = (chart.clone(), model.clone());
        remember_keyed((chart.clone(), model.clone()), move || chart.ranges(&model))
    };
    let extra_store = model.extra_store();
    let context = Rc::new(CartesianMeasuringContext {
        layer_padding: chart.layer_padding(&extra_store),
        measuring: MeasuringContext { canvas_size: Size::Zero, density, layout_direction, text_measurer, extra_store },
        model,
        ranges,
        scroll_enabled: false,
        zoom_enabled: false,
    });
    let sized = move |context: &CartesianMeasuringContext, size: Size| {
        let mut context = context.clone();
        context.measuring.canvas_size = size;
        context
    };
    let of_width = {
        let (chart, context) = (chart.clone(), context.clone());
        move || chart.natural_width(&sized(&context, Size::new(10_000.0, area_height)))
    };
    let of_height = {
        let (chart, context) = (chart.clone(), context.clone());
        move |width: f32| area_height + chart.vertical_extras(&sized(&context, Size::new(width, area_height)))
    };
    Canvas(chart_size(modifier, of_width, of_height), move |scope| {
        let size = scope.size();
        if size.width > 0.0 && size.height > 0.0 {
            chart.draw(&sized(&context, size), scope);
        }
    });
}
