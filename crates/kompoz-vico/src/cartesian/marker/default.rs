//! The default marker (Vico's `DefaultCartesianMarker`): a label of the values, indicators on them, a guideline.

use super::{
    CandlestickCartesianLayerMarkerTarget, CartesianMarker, CartesianMarkerTarget, ColumnCartesianLayerMarkerTarget,
    LineCartesianLayerMarkerTarget,
};
use crate::cartesian::context::{
    CartesianDrawingContext, CartesianLayerDimensions, CartesianLayerMargins, CartesianMeasuringContext,
};
use crate::cartesian::data::CartesianChartModel;
use crate::common::{
    Component, DecimalFormat, DefaultTextLayoutSize, Lambda, LineComponent, MarkerCornerBasedShape, MarkerTickPosition,
    PositionHorizontal, PositionVertical, SameValue, ShapeComponent, TextComponent, format_value, interface_eq,
    parts_eq, remember_equal,
};
use kompoz_graphics::{Color, Dp, Rect};
use kompoz_runtime::{kompozable, named};
use kompoz_text::{AnnotatedString, AnnotatedStringBuilder, SpanStyle, build_annotated_string};
use std::any::Any;
use std::rc::Rc;

/// Where the label goes (Vico's `DefaultCartesianMarker.LabelPosition`): over the layers, under them, at the topmost
/// point (under it where there is no room over it), over it, or under the lowest.
///
/// Kotlin: `DefaultCartesianMarker.LabelPosition`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LabelPosition {
    Top,
    Bottom,
    AroundPoint,
    AbovePoint,
    BelowPoint,
}

/// What the label says (Vico's `fun interface DefaultCartesianMarker.ValueFormatter`):
/// [`default_marker_value_formatter`], or any closure `(context, targets) -> text` (a `String`, an `AnnotatedString`).
///
/// Kotlin: `DefaultCartesianMarker.ValueFormatter`
pub trait MarkerValueFormatter {
    fn format(
        &self,
        context: &CartesianDrawingContext<'_, '_>,
        targets: &[Rc<dyn CartesianMarkerTarget>],
    ) -> AnnotatedString;
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(MarkerValueFormatter);

impl<F, R> MarkerValueFormatter for F
where
    F: Fn(&CartesianDrawingContext<'_, '_>, &[Rc<dyn CartesianMarkerTarget>]) -> R,
    R: Into<AnnotatedString>,
{
    fn format(
        &self,
        context: &CartesianDrawingContext<'_, '_>,
        targets: &[Rc<dyn CartesianMarkerTarget>],
    ) -> AnnotatedString {
        self(context, targets).into()
    }
}

/// The values, in their colors (Vico's `DefaultValueFormatter`): a line's points' y-values; a stack's sum and its
/// columns' values; a candle's four prices (its closing alone among others).
#[derive(Clone, PartialEq, Debug)]
pub struct DefaultMarkerValueFormatter {
    format: DecimalFormat,
    color_code: bool,
}

/// The default value formatter (Vico's `DefaultCartesianMarker.ValueFormatter.default`).
///
/// Kotlin: `DefaultCartesianMarker.ValueFormatter.default(decimalCount: Int = 2, decimalSeparator: String = ".", thousandsSeparator: String = "", prefix: String = "", suffix: String = "", colorCode: Boolean = true)`
#[named]
pub fn default_marker_value_formatter(
    #[default(2)] decimal_count: i32,
    #[default(".".to_string())] decimal_separator: String,
    #[default(String::new())] thousands_separator: String,
    #[default(String::new())] prefix: String,
    #[default(String::new())] suffix: String,
    #[default(true)] color_code: bool,
) -> Rc<dyn MarkerValueFormatter> {
    let format = DecimalFormat { decimal_count, decimal_separator, thousands_separator, prefix, suffix };
    Rc::new(DefaultMarkerValueFormatter { format, color_code })
}

impl DefaultMarkerValueFormatter {
    fn value(&self, b: &mut AnnotatedStringBuilder, y: f64, color: Option<Color>) {
        let text = format_value(y, &self.format);
        match color.filter(|_| self.color_code) {
            Some(color) => b.with_style(SpanStyle { color, ..SpanStyle::default() }, |b| b.append(text.as_str())),
            None => b.append(text.as_str()),
        }
    }

    fn target(&self, b: &mut AnnotatedStringBuilder, target: &dyn CartesianMarkerTarget, shorten: bool) {
        let any = target.as_any();
        if let Some(t) = any.downcast_ref::<CandlestickCartesianLayerMarkerTarget>() {
            if shorten {
                self.value(b, t.entry.closing, Some(t.closing_color));
                return;
            }
            let prices = [
                ("O ", t.entry.opening, t.opening_color),
                ("C ", t.entry.closing, t.closing_color),
                ("L ", t.entry.low, t.low_color),
                ("H ", t.entry.high, t.high_color),
            ];
            for (i, (name, value, color)) in prices.into_iter().enumerate() {
                if i > 0 {
                    b.append(", ");
                }
                b.append(name);
                self.value(b, value, Some(color));
            }
        } else if let Some(t) = any.downcast_ref::<ColumnCartesianLayerMarkerTarget>() {
            let sum = t.columns.len() > 1;
            if sum {
                self.value(b, t.columns.iter().map(|c| c.entry.y).sum(), None);
                b.append(" (");
            }
            for (i, column) in t.columns.iter().enumerate() {
                if i > 0 {
                    b.append(", ");
                }
                self.value(b, column.entry.y, Some(column.color));
            }
            if sum {
                b.append(")");
            }
        } else if let Some(t) = any.downcast_ref::<LineCartesianLayerMarkerTarget>() {
            for (i, point) in t.points.iter().enumerate() {
                if i > 0 {
                    b.append(", ");
                }
                self.value(b, point.entry.y, Some(point.color));
            }
        } else {
            panic!("kompoz: DefaultCartesianMarker: an unexpected `CartesianMarker.Target` implementation");
        }
    }
}

impl MarkerValueFormatter for DefaultMarkerValueFormatter {
    fn format(
        &self,
        _: &CartesianDrawingContext<'_, '_>,
        targets: &[Rc<dyn CartesianMarkerTarget>],
    ) -> AnnotatedString {
        build_annotated_string(|b| {
            for (i, target) in targets.iter().enumerate() {
                if i > 0 {
                    b.append(", ");
                }
                self.target(b, &**target, targets.len() > 1);
            }
        })
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

type Indicator = Lambda<dyn Fn(Color) -> Rc<dyn Component>>;

/// A label of the values at an x, over the layers by default, with an indicator on each value and a guideline
/// down the layers (Vico's `DefaultCartesianMarker`). A label whose background is a shape component of a
/// [`MarkerCornerBasedShape`] points at them.
#[derive(Debug)]
pub struct DefaultCartesianMarker {
    label: TextComponent,
    value_formatter: Rc<dyn MarkerValueFormatter>,
    label_position: LabelPosition,
    indicator: Option<Indicator>,
    indicator_size: Dp,
    guideline: Option<LineComponent>,
}

parts_eq!(DefaultCartesianMarker { label, label_position, indicator, indicator_size, guideline; value_formatter });

fn indicator_lambda(indicator: Option<Rc<dyn Fn(Color) -> Rc<dyn Component>>>) -> Option<Indicator> {
    indicator.map(|f| Lambda::new::<Rc<dyn Fn(Color) -> Rc<dyn Component>>>(f, None))
}

/// A default marker.
///
/// Kotlin: `DefaultCartesianMarker(label: TextComponent, valueFormatter: DefaultCartesianMarker.ValueFormatter = DefaultCartesianMarker.ValueFormatter.default(), labelPosition: DefaultCartesianMarker.LabelPosition = DefaultCartesianMarker.LabelPosition.Top, indicator: ((Color) -> Component)? = null, indicatorSize: Dp = 16.dp, guideline: LineComponent? = null)`
#[named(type)]
pub fn DefaultCartesianMarker(
    label: TextComponent,
    #[default(default_marker_value_formatter())] value_formatter: Rc<dyn MarkerValueFormatter>,
    #[default(LabelPosition::Top)] label_position: LabelPosition,
    #[default(None)] indicator: Option<Rc<dyn Fn(Color) -> Rc<dyn Component>>>,
    #[default(Dp(16.0))] indicator_size: Dp,
    #[default(None)] guideline: Option<LineComponent>,
) -> DefaultCartesianMarker {
    let indicator = indicator_lambda(indicator);
    DefaultCartesianMarker { label, value_formatter, label_position, indicator, indicator_size, guideline }
}

/// The y of a target's topmost value, and of its lowest.
fn extreme_y(target: &dyn CartesianMarkerTarget, top: bool) -> f32 {
    let pick = |ys: &mut dyn Iterator<Item = f32>| {
        ys.fold(if top { f32::INFINITY } else { f32::NEG_INFINITY }, |a, y| if top { a.min(y) } else { a.max(y) })
    };
    let any = target.as_any();
    if let Some(t) = any.downcast_ref::<CandlestickCartesianLayerMarkerTarget>() {
        if top { t.high_canvas_y } else { t.low_canvas_y }
    } else if let Some(t) = any.downcast_ref::<ColumnCartesianLayerMarkerTarget>() {
        pick(&mut t.columns.iter().map(|c| c.canvas_y))
    } else if let Some(t) = any.downcast_ref::<LineCartesianLayerMarkerTarget>() {
        pick(&mut t.points.iter().map(|p| p.canvas_y))
    } else {
        panic!("kompoz: DefaultCartesianMarker: an unexpected `CartesianMarker.Target` implementation")
    }
}

impl DefaultCartesianMarker {
    /// The shape of its label's background, where that is a marker's.
    fn marker_shape(&self) -> Option<&MarkerCornerBasedShape> {
        let background = self.label.background.as_ref()?;
        let shape = background.__same()?.same_as_any().downcast_ref::<ShapeComponent>()?;
        shape.shape.shape_as_any().downcast_ref::<MarkerCornerBasedShape>()
    }

    fn tick_size(&self, context: &CartesianMeasuringContext) -> f32 {
        self.marker_shape().map_or(0.0, |s| context.px(s.tick_size))
    }

    fn draw_indicator(&self, context: &mut CartesianDrawingContext<'_, '_>, x: f32, y: f32, color: Color) {
        let Some(indicator) = &self.indicator else { return };
        let half = context.px(self.indicator_size) / 2.0;
        (indicator.f)(color).draw(&mut context.drawing(), x - half, y - half, x + half, y + half);
    }

    fn draw_label(&self, context: &mut CartesianDrawingContext<'_, '_>, targets: &[Rc<dyn CartesianMarkerTarget>]) {
        let text = self.value_formatter.format(context, targets);
        let layer = context.layer_bounds;
        let target_x = targets.iter().map(|t| t.canvas_x()).sum::<f32>() / targets.len() as f32;
        let bounds = self.label.bounds(context, &text, layer.width() as i32, DefaultTextLayoutSize, 0.0, false);
        let half_width = bounds.width() / 2.0;
        let x = fit_x(target_x, layer, half_width);
        let tick = self.tick_size(context);
        let shape = self.marker_shape();
        if let Some(shape) = shape {
            shape.set_tick_x(Some(target_x - x));
        }
        let (tick_position, y, vertical) = match self.label_position {
            LabelPosition::Top => (MarkerTickPosition::Bottom, layer.top - tick, PositionVertical::Top),
            LabelPosition::Bottom => (MarkerTickPosition::Top, layer.bottom + tick, PositionVertical::Bottom),
            LabelPosition::AroundPoint | LabelPosition::AbovePoint => {
                let top = targets.iter().map(|t| extreme_y(&**t, true)).fold(f32::INFINITY, f32::min);
                let flip =
                    self.label_position == LabelPosition::AroundPoint && top - bounds.height() - tick < layer.top;
                if flip {
                    (MarkerTickPosition::Top, top + tick, PositionVertical::Bottom)
                } else {
                    (MarkerTickPosition::Bottom, top - tick, PositionVertical::Top)
                }
            }
            LabelPosition::BelowPoint => {
                let bottom = targets.iter().map(|t| extreme_y(&**t, false)).fold(f32::NEG_INFINITY, f32::max);
                (MarkerTickPosition::Top, bottom + tick, PositionVertical::Bottom)
            }
        };
        if let Some(shape) = shape {
            shape.set_tick_position(tick_position);
        }
        let max_width = (2.0 * (layer.right - x).min(x - layer.left)).ceil() as i32;
        let center = PositionHorizontal::Center;
        self.label.draw(&mut context.drawing(), text, x, y, center, vertical, max_width, DefaultTextLayoutSize, 0.0);
    }
}

/// `x` moved for something `half_width` either side of it to be in `bounds` (Vico's `overrideXPositionToFit`).
fn fit_x(x: f32, bounds: Rect, half_width: f32) -> f32 {
    if x - half_width < bounds.left {
        bounds.left + half_width
    } else if x + half_width > bounds.right {
        bounds.right - half_width
    } else {
        x
    }
}

impl CartesianMarker for DefaultCartesianMarker {
    fn draw_over_layers(
        &self,
        context: &mut CartesianDrawingContext<'_, '_>,
        targets: &[Rc<dyn CartesianMarkerTarget>],
    ) {
        if let Some(guideline) = &self.guideline {
            let mut drawn: Vec<f32> = Vec::new();
            for x in targets.iter().map(|t| t.canvas_x()) {
                if !drawn.contains(&x) {
                    drawn.push(x);
                    let layer = context.layer_bounds;
                    guideline.draw_vertical(&mut context.drawing(), x, layer.top, layer.bottom, 1.0);
                }
            }
        }
        for target in targets {
            let any: &dyn Any = target.as_any();
            let x = target.canvas_x();
            if let Some(t) = any.downcast_ref::<CandlestickCartesianLayerMarkerTarget>() {
                self.draw_indicator(context, x, t.opening_canvas_y, t.opening_color);
                self.draw_indicator(context, x, t.closing_canvas_y, t.closing_color);
                self.draw_indicator(context, x, t.low_canvas_y, t.low_color);
                self.draw_indicator(context, x, t.high_canvas_y, t.high_color);
            } else if let Some(t) = any.downcast_ref::<ColumnCartesianLayerMarkerTarget>() {
                for column in &t.columns {
                    self.draw_indicator(context, x, column.canvas_y, column.color);
                }
            } else if let Some(t) = any.downcast_ref::<LineCartesianLayerMarkerTarget>() {
                for point in &t.points {
                    self.draw_indicator(context, x, point.canvas_y, point.color);
                }
            }
        }
        self.draw_label(context, targets);
    }

    fn update_layer_margins(
        &self,
        context: &CartesianMeasuringContext,
        layer_margins: &mut CartesianLayerMargins,
        _: &CartesianLayerDimensions,
        _: &CartesianChartModel,
    ) {
        let max = DefaultTextLayoutSize;
        let height = || self.label.bounds(context, &AnnotatedString::from(""), max, max, 0.0, true).height();
        match self.label_position {
            LabelPosition::Top | LabelPosition::AbovePoint => {
                layer_margins.ensure_values_at_least(0.0, height() + self.tick_size(context), 0.0, 0.0);
            }
            LabelPosition::Bottom | LabelPosition::BelowPoint => {
                layer_margins.ensure_values_at_least(0.0, 0.0, 0.0, height() + self.tick_size(context));
            }
            // (in the layers' area)
            LabelPosition::AroundPoint => {}
        }
    }

    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// A default marker remembered for its values (Vico's `rememberDefaultCartesianMarker`): `label` draws the values
/// `value_formatter` writes, where `label_position` says; `indicator` makes the component drawn on each value in its
/// color, `indicator_size` across; `guideline` is drawn down the layers at the x.
#[kompozable]
pub fn remember_default_cartesian_marker(
    label: TextComponent,
    #[default(default_marker_value_formatter())] value_formatter: Rc<dyn MarkerValueFormatter>,
    #[default(LabelPosition::Top)] label_position: LabelPosition,
    #[default(None)] indicator: Option<Rc<dyn Fn(Color) -> Rc<dyn Component>>>,
    #[default(Dp(16.0))] indicator_size: Dp,
    #[default(None)] guideline: Option<LineComponent>,
) -> Rc<dyn CartesianMarker> {
    let indicator = indicator_lambda(indicator);
    let made = DefaultCartesianMarker { label, value_formatter, label_position, indicator, indicator_size, guideline };
    remember_equal::<Rc<dyn CartesianMarker>>(Rc::new(made))
}
