use super::{
    AxisFrame, AxisParts, AxisPositionHorizontal, BaseAxisSize, HorizontalAxisItemPlacer, LineDrawingOrder,
    TickPosition, TitlePosition, aligned_item_placer, auto_axis_size, draw_title, remember_axis_guideline_component,
    remember_axis_label_component, remember_axis_line_component, remember_axis_tick_component,
};
use crate::cartesian::context::{
    CartesianDrawingContext, CartesianLayerDimensions, CartesianLayerMargins, CartesianMeasuringContext,
};
use crate::cartesian::data::{CartesianValueFormatter, decimal_value_formatter, format_for_axis};
use crate::common::{
    DefaultTextLayoutSize, ExtraStore, LineComponent, PositionHorizontal, PositionVertical, TextComponent,
    extra_lambda, parts_eq, remember_equal,
};
use kompoz_graphics::{Dp, Rect};
use kompoz_runtime::kompozable;
use kompoz_text::AnnotatedString;
use kompoz_ui::graphics_context::ClipOp;
use std::ops::RangeInclusive;
use std::rc::Rc;

/// The most an axis sized `Auto` takes.
const MaxAutoHeight: Dp = Dp(64.0);

/// An axis of x-values (Vico's `HorizontalAxis`): [`remember_top_axis`], [`remember_bottom_axis`].
#[derive(Clone, Debug)]
pub struct HorizontalAxis {
    pub(crate) position: AxisPositionHorizontal,
    parts: AxisParts,
    item_placer: Rc<dyn HorizontalAxisItemPlacer>,
}

parts_eq!(HorizontalAxis { position, parts; item_placer });

/// What one drawing of it works out once.
struct Drawn {
    full: RangeInclusive<f64>,
    labels: Vec<f64>,
    lines: Option<Vec<f64>>,
    left: f32,
    right: f32,
}

impl HorizontalAxis {
    pub fn position(&self) -> AxisPositionHorizontal {
        self.position
    }

    fn is_top(&self) -> bool {
        self.position == AxisPositionHorizontal::Top
    }

    // ---- Measuring ----

    /// The largest of a size of the values' labels.
    fn largest(&self, context: &CartesianMeasuringContext, values: Vec<f64>, size: fn(Rect) -> f32) -> f32 {
        if self.parts.label.is_none() {
            return 0.0;
        }
        let of = |v: f64| {
            let text = format_for_axis(&*self.parts.value_formatter, context, v, None);
            size(self.parts.label_bounds(context, &text, true))
        };
        values.into_iter().map(of).fold(0.0, f32::max)
    }

    fn max_label_width(&self, context: &CartesianMeasuringContext, dimensions: &CartesianLayerDimensions) -> f32 {
        let full = context.get_full_x_range(dimensions);
        let values = self.item_placer.get_width_measurement_label_values(context, dimensions, full);
        self.largest(context, values, Rect::width)
    }

    /// The paddings its first and last labels need to be whole.
    pub(crate) fn update_layer_dimensions(
        &self,
        context: &CartesianMeasuringContext,
        dimensions: &mut CartesianLayerDimensions,
    ) {
        if self.parts.label.is_none() || self.item_placer.get_shift_extreme_labels(context) {
            return;
        }
        let r = &context.ranges;
        let label_width = self.max_label_width(context, dimensions);
        let half_width = |v: f64| self.largest(context, vec![v], Rect::width) / 2.0;
        // (less how far it is from the end: as the content is when all of it is to fit the canvas)
        let steps = r.x_length() / r.x_step;
        let spacing = if steps > 0.0 {
            f64::from(dimensions.x_spacing).min(f64::from(context.canvas_size.width) / steps)
        } else {
            0.0
        };
        let from_end = |x: f64| if context.zoom_enabled { 0.0 } else { (x / r.x_step * spacing) as f32 };
        if let Some(first) = self.item_placer.get_first_label_value(context, label_width) {
            let padding = half_width(first) - from_end(first - r.min_x);
            dimensions.ensure_values_at_least(0.0, 0.0, 0.0, padding, 0.0);
        }
        if let Some(last) = self.item_placer.get_last_label_value(context, label_width) {
            let padding = half_width(last) - from_end(r.max_x - last);
            dimensions.ensure_values_at_least(0.0, 0.0, 0.0, 0.0, padding);
        }
    }

    /// Its height, and the room its lines need at the layers' ends.
    pub(crate) fn update_layer_margins(
        &self,
        context: &CartesianMeasuringContext,
        frame: &mut AxisFrame,
        margins: &mut CartesianLayerMargins,
        dimensions: &CartesianLayerDimensions,
    ) {
        let label_width = self.max_label_width(context, dimensions);
        frame.max_label_width = Some(label_width);
        let tick = self.parts.tick_thickness(context);
        let start = self.item_placer.get_start_layer_margin(context, dimensions, tick, label_width);
        let mut end = self.item_placer.get_end_layer_margin(context, dimensions, tick, label_width);
        let title = self.parts.title(context).map_or(Rect::default(), |(text, component)| {
            let width = context.canvas_size.width as i32;
            component.bounds(context, &text, width, DefaultTextLayoutSize, 0.0, false)
        });
        let at_end = self.parts.title_position == TitlePosition::End;
        if at_end {
            end += title.width();
        }
        frame.title_size = if at_end { 0.0 } else { title.height() };
        let height = match &self.parts.size {
            BaseAxisSize::Auto(min, max) => {
                let full = context.get_full_x_range(dimensions);
                let values =
                    self.item_placer.get_height_measurement_label_values(context, dimensions, full, label_width);
                let labels = self.largest(context, values, Rect::height);
                let lines = self.parts.line_thickness(context) + self.parts.outward_tick_length(context);
                let height = (labels + lines + frame.title_size).max(if at_end { title.height() } else { 0.0 });
                height.min(context.px(MaxAutoHeight)).min(context.px(*max)).max(context.px(*min))
            }
            BaseAxisSize::Fixed(height) => context.px(*height),
            BaseAxisSize::Text(text) => {
                let lines = self.parts.line_thickness(context) + self.parts.outward_tick_length(context);
                self.parts.label_bounds(context, text, false).height() + lines + frame.title_size
            }
        };
        let (top, bottom) = if self.is_top() { (height, 0.0) } else { (0.0, height) };
        margins.ensure_values_at_least(start, top, end, bottom);
    }

    // ---- Drawing ----

    pub(crate) fn line_bounds(&self, context: &CartesianDrawingContext<'_, '_>, frame: &AxisFrame) -> Rect {
        let (line, layer) = (self.parts.line_thickness(context), context.layer_bounds);
        let tick = self.parts.tick_thickness(context);
        let extension = if self.item_placer.get_shift_extreme_lines(context) { tick } else { tick / 2.0 };
        let top = if self.is_top() { frame.bounds.bottom - line } else { frame.bounds.top };
        Rect { left: layer.left - extension, top, right: layer.right + extension, bottom: top + line }
    }

    /// What it draws, and from where to where: over the vertical axes' lines.
    fn drawn(&self, context: &CartesianDrawingContext<'_, '_>, frame: &AxisFrame, vertical_lines: &[Rect]) -> Drawn {
        let full = context.get_full_x_range(&context.layer_dimensions);
        let visible = context.get_visible_x_range();
        let label_width = frame.max_label_width.unwrap_or(0.0);
        let (dimensions, tick) = (&context.layer_dimensions, self.parts.tick_thickness(context));
        let start = self.item_placer.get_start_layer_margin(context, dimensions, tick, label_width);
        let end = self.item_placer.get_end_layer_margin(context, dimensions, tick, label_width);
        let (at_left, at_right) = if context.is_ltr() { (start, end) } else { (end, start) };
        let lines = vertical_lines.iter().filter(|l| !l.is_empty());
        Drawn {
            labels: self.item_placer.get_label_values(context, visible.clone(), full.clone(), label_width),
            lines: self.item_placer.get_line_values(context, visible, full.clone(), label_width),
            left: lines.clone().map(|l| l.left).fold(frame.bounds.left - at_left, f32::min),
            right: lines.map(|l| l.right).fold(frame.bounds.right + at_right, f32::max),
            full,
        }
    }

    fn clip(&self, context: &mut CartesianDrawingContext<'_, '_>, frame: &AxisFrame, drawn: &Drawn) {
        let (layer, b) = (context.layer_bounds, frame.bounds);
        let (top, bottom) = (b.top.min(layer.top), b.bottom.max(layer.bottom));
        context.scope.canvas().clip_rect_ltrb(drawn.left, top, drawn.right, bottom, ClipOp::Intersect);
    }

    pub(crate) fn draw_under_layers(
        &self,
        context: &mut CartesianDrawingContext<'_, '_>,
        frame: &AxisFrame,
        vertical_lines: &[Rect],
    ) {
        let drawn = self.drawn(context, frame, vertical_lines);
        self.draw_labels(context, frame, &drawn);
        if self.parts.line_drawing_order == LineDrawingOrder::UnderLayers {
            self.draw_line_and_ticks(context, frame, &drawn);
        }
        self.draw_title(context, frame, &drawn);
        self.draw_guidelines(context, &drawn);
    }

    pub(crate) fn draw_over_layers(
        &self,
        context: &mut CartesianDrawingContext<'_, '_>,
        frame: &AxisFrame,
        vertical_lines: &[Rect],
    ) {
        if self.parts.line_drawing_order == LineDrawingOrder::OverLayers {
            let drawn = self.drawn(context, frame, vertical_lines);
            self.draw_line_and_ticks(context, frame, &drawn);
        }
    }

    fn draw_labels(&self, context: &mut CartesianDrawingContext<'_, '_>, frame: &AxisFrame, drawn: &Drawn) {
        let Some(label) = &self.parts.label else { return };
        let b = frame.bounds;
        let out = self.parts.line_thickness(context) + self.parts.outward_tick_length(context);
        let (y, vertical) = if self.is_top() {
            (b.bottom - out, PositionVertical::Top)
        } else {
            (b.top + out, PositionVertical::Bottom)
        };
        let max_height = (b.height() - out - frame.title_size).ceil().max(0.0) as i32;
        let shift = self.item_placer.get_shift_extreme_labels(context);
        let (labels, last) = (&drawn.labels, drawn.labels.len().saturating_sub(1));
        let px_per_x = f64::from(context.layer_dimensions.x_spacing) / context.ranges.x_step;
        let start = context.content_start();
        context.scope.canvas().save();
        self.clip(context, frame, drawn);
        for (i, &x) in labels.iter().enumerate() {
            // (as far as the labels beside it, or as the content's ends on both sides)
            let before = x - if i > 0 { labels[i - 1] } else { 2.0 * drawn.full.start() - x };
            let after = if i < last { labels[i + 1] } else { 2.0 * drawn.full.end() - x } - x;
            let (horizontal, room) = match i {
                0 if shift => (PositionHorizontal::End, if i < last { after } else { drawn.full.end() - x }),
                _ if shift && i == last => (PositionHorizontal::Start, before),
                _ => (PositionHorizontal::Center, before.min(after)),
            };
            let max_width = (room * px_per_x).ceil() as i32;
            let text = format_for_axis(&*self.parts.value_formatter, context, x, None);
            let (at, rotation) = (start + context.x_offset(x), self.parts.label_rotation_degrees);
            label.draw(&mut context.drawing(), text, at, y, horizontal, vertical, max_width, max_height, rotation);
        }
        context.scope.canvas().restore();
    }

    fn draw_title(&self, context: &mut CartesianDrawingContext<'_, '_>, frame: &AxisFrame, drawn: &Drawn) {
        let Some((text, component)) = self.parts.title(context) else { return };
        let (b, canvas) = (frame.bounds, context.canvas_size);
        match self.parts.title_position {
            TitlePosition::Side => {
                let (y, vertical) =
                    if self.is_top() { (b.top, PositionVertical::Bottom) } else { (b.bottom, PositionVertical::Top) };
                let (at, room) = ((b.center().x, y), (b.width(), canvas.height));
                draw_title(context, frame, component, text, at, PositionHorizontal::Center, vertical, room, 0.0);
            }
            TitlePosition::End => {
                let line = self.line_bounds(context, frame);
                let (x, room) =
                    if context.is_ltr() { (drawn.right, canvas.width - drawn.right) } else { (drawn.left, drawn.left) };
                let (at, room) = ((x, (line.top + line.bottom) / 2.0), (room, canvas.height));
                let (end, center) = (PositionHorizontal::End, PositionVertical::Center);
                draw_title(context, frame, component, text, at, end, center, room, 0.0);
            }
        }
    }

    fn draw_line_and_ticks(&self, context: &mut CartesianDrawingContext<'_, '_>, frame: &AxisFrame, drawn: &Drawn) {
        let line_bounds = self.line_bounds(context, frame);
        let (thickness, length) = (line_bounds.height(), self.parts.tick_length(context));
        let start = context.content_start();
        context.scope.canvas().save();
        self.clip(context, frame, drawn);
        if let Some(line) = &self.parts.line {
            let y = (line_bounds.top + line_bounds.bottom) / 2.0;
            line.draw_horizontal(&mut context.drawing(), drawn.left, drawn.right, y, 1.0);
        }
        if let Some(tick) = &self.parts.tick {
            let top = match self.parts.tick_position {
                TickPosition::Cross => line_bounds.top - length / 2.0,
                side if (side == TickPosition::Outside) == self.is_top() => line_bounds.top - length,
                _ => line_bounds.top,
            };
            for &x in drawn.lines.as_ref().unwrap_or(&drawn.labels) {
                let at = start + context.x_offset(x) + self.lines_correction(context, x, &drawn.full);
                tick.draw_vertical(&mut context.drawing(), at, top, top + thickness + length, 1.0);
            }
        }
        context.scope.canvas().restore();
    }

    /// The lines at the content's ends are beyond it, where they are shifted.
    fn lines_correction(&self, context: &CartesianDrawingContext<'_, '_>, x: f64, full: &RangeInclusive<f64>) -> f32 {
        let half = self.parts.tick_thickness(context) / 2.0 * context.sign();
        match x {
            _ if !self.item_placer.get_shift_extreme_lines(context) => 0.0,
            x if x == *full.start() => -half,
            x if x == *full.end() => half,
            _ => 0.0,
        }
    }

    fn draw_guidelines(&self, context: &mut CartesianDrawingContext<'_, '_>, drawn: &Drawn) {
        let Some(guideline) = &self.parts.guideline else { return };
        let (layer, start) = (context.layer_bounds, context.content_start());
        context.scope.canvas().save();
        context.scope.canvas().clip_rect_ltrb(layer.left, layer.top, layer.right, layer.bottom, ClipOp::Intersect);
        for &x in drawn.lines.as_ref().unwrap_or(&drawn.labels) {
            // (none at the ends)
            if x != *drawn.full.start() && x != *drawn.full.end() {
                let at = start + context.x_offset(x);
                guideline.draw_vertical(&mut context.drawing(), at, layer.top, layer.bottom, 1.0);
            }
        }
        context.scope.canvas().restore();
    }
}

/// An axis of x-values at the top (Vico's `HorizontalAxis.rememberTop`): `None` for a part it shouldn't have.
///
/// Kotlin: `HorizontalAxis.rememberTop(...)`
#[kompozable]
pub fn remember_top_axis(
    #[default(Some(remember_axis_line_component()))] line: Option<LineComponent>,
    #[default(Some(remember_axis_label_component()))] label: Option<TextComponent>,
    #[default(0.0)] label_rotation_degrees: f32,
    #[default(decimal_value_formatter())] value_formatter: Rc<dyn CartesianValueFormatter>,
    #[default(Some(remember_axis_tick_component()))] tick: Option<LineComponent>,
    #[default(Dp(4.0))] tick_length: Dp,
    #[default(Some(remember_axis_guideline_component()))] guideline: Option<LineComponent>,
    #[default(aligned_item_placer())] item_placer: Rc<dyn HorizontalAxisItemPlacer>,
    #[default(auto_axis_size())] size: BaseAxisSize,
    #[default(None)] title_component: Option<TextComponent>,
    #[default(|_: &ExtraStore| None)] title: impl Fn(&ExtraStore) -> Option<AnnotatedString> + 'static,
    #[default(TickPosition::Outside)] tick_position: TickPosition,
    #[default(LineDrawingOrder::UnderLayers)] line_drawing_order: LineDrawingOrder,
    #[default(TitlePosition::Side)] title_position: TitlePosition,
) -> HorizontalAxis {
    let parts = AxisParts {
        line,
        label,
        label_rotation_degrees,
        value_formatter,
        tick,
        tick_length,
        guideline,
        size,
        title_component,
        title: extra_lambda(title),
        tick_position,
        line_drawing_order,
        title_position,
    };
    remember_equal(HorizontalAxis { position: AxisPositionHorizontal::Top, parts, item_placer })
}

/// An axis of x-values at the bottom (Vico's `HorizontalAxis.rememberBottom`): `None` for a part it shouldn't have.
///
/// Kotlin: `HorizontalAxis.rememberBottom(...)`
#[kompozable]
pub fn remember_bottom_axis(
    #[default(Some(remember_axis_line_component()))] line: Option<LineComponent>,
    #[default(Some(remember_axis_label_component()))] label: Option<TextComponent>,
    #[default(0.0)] label_rotation_degrees: f32,
    #[default(decimal_value_formatter())] value_formatter: Rc<dyn CartesianValueFormatter>,
    #[default(Some(remember_axis_tick_component()))] tick: Option<LineComponent>,
    #[default(Dp(4.0))] tick_length: Dp,
    #[default(Some(remember_axis_guideline_component()))] guideline: Option<LineComponent>,
    #[default(aligned_item_placer())] item_placer: Rc<dyn HorizontalAxisItemPlacer>,
    #[default(auto_axis_size())] size: BaseAxisSize,
    #[default(None)] title_component: Option<TextComponent>,
    #[default(|_: &ExtraStore| None)] title: impl Fn(&ExtraStore) -> Option<AnnotatedString> + 'static,
    #[default(TickPosition::Outside)] tick_position: TickPosition,
    #[default(LineDrawingOrder::UnderLayers)] line_drawing_order: LineDrawingOrder,
    #[default(TitlePosition::Side)] title_position: TitlePosition,
) -> HorizontalAxis {
    let parts = AxisParts {
        line,
        label,
        label_rotation_degrees,
        value_formatter,
        tick,
        tick_length,
        guideline,
        size,
        title_component,
        title: extra_lambda(title),
        tick_position,
        line_drawing_order,
        title_position,
    };
    remember_equal(HorizontalAxis { position: AxisPositionHorizontal::Bottom, parts, item_placer })
}
