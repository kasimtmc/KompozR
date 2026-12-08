use super::{
    AxisFrame, AxisParts, AxisPositionVertical, BaseAxisSize, LineDrawingOrder, TickPosition, TitlePosition,
    VerticalAxisItemPlacer, auto_axis_size, beside, draw_title, remember_axis_guideline_component,
    remember_axis_label_component, remember_axis_line_component, remember_axis_tick_component, step_item_placer,
};
use crate::cartesian::context::{CartesianDrawingContext, CartesianLayerMargins, CartesianMeasuringContext};
use crate::cartesian::data::{CartesianValueFormatter, decimal_value_formatter, format_for_axis};
use crate::common::{
    DefaultTextLayoutSize, ExtraStore, LineComponent, PositionHorizontal, PositionVertical, TextComponent,
    extra_lambda, parts_eq, remember_equal,
};
use kompoz_graphics::{Dp, Rect};
use kompoz_runtime::kompozable;
use kompoz_text::AnnotatedString;
use std::rc::Rc;

/// Which side of a vertical axis's line its labels are on (Vico's `VerticalAxis.HorizontalLabelPosition`).
///
/// Kotlin: `VerticalAxis.HorizontalLabelPosition`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HorizontalLabelPosition {
    Outside,
    Inside,
}

/// An axis of y-values (Vico's `VerticalAxis`): [`remember_start_axis`], [`remember_end_axis`].
#[derive(Clone, Debug)]
pub struct VerticalAxis {
    pub(crate) position: AxisPositionVertical,
    parts: AxisParts,
    horizontal_label_position: HorizontalLabelPosition,
    vertical_label_position: PositionVertical,
    item_placer: Rc<dyn VerticalAxisItemPlacer>,
}

parts_eq!(VerticalAxis { position, parts, horizontal_label_position, vertical_label_position; item_placer });

const TitleRotationDegrees: f32 = 90.0;

impl VerticalAxis {
    pub fn position(&self) -> AxisPositionVertical {
        self.position
    }

    fn on_left(&self, context: &CartesianMeasuringContext) -> bool {
        (self.position == AxisPositionVertical::Start) == context.is_ltr()
    }

    /// Whether the labels are before their ticks' ends.
    fn labels_at_start(&self) -> bool {
        (self.position == AxisPositionVertical::Start)
            == (self.horizontal_label_position == HorizontalLabelPosition::Outside)
    }

    // ---- Measuring ----

    /// The room over and under the layers, and the labels' height.
    pub(crate) fn update_layer_margins(
        &self,
        context: &CartesianMeasuringContext,
        frame: &mut AxisFrame,
        margins: &mut CartesianLayerMargins,
    ) {
        let height_of = |v: f64| {
            let text = format_for_axis(&*self.parts.value_formatter, context, v, Some(self.position));
            self.parts.label_bounds(context, &text, false).height()
        };
        frame.max_label_height = if self.parts.label.is_some() {
            let values = self.item_placer.get_height_measurement_label_values(context, self.position);
            values.into_iter().map(height_of).fold(0.0, f32::max)
        } else {
            0.0
        };
        let title_height = match self.parts.title(context) {
            Some((text, component)) if self.parts.title_position == TitlePosition::End => {
                let width = context.canvas_size.width as i32;
                component.bounds(context, &text, width, DefaultTextLayoutSize, 0.0, false).height()
            }
            _ => 0.0,
        };
        let lines = self.parts.line_thickness(context).max(self.parts.tick_thickness(context));
        let (position, label_height) = (self.vertical_label_position, frame.max_label_height);
        let top = self.item_placer.get_top_layer_margin(context, position, label_height, lines);
        let bottom = self.item_placer.get_bottom_layer_margin(context, position, label_height, lines);
        margins.ensure_values_at_least(0.0, top + title_height, 0.0, bottom);
    }

    /// Its width, the layers being `layer_height` tall.
    pub(crate) fn update_horizontal_layer_margins(
        &self,
        context: &CartesianMeasuringContext,
        frame: &mut AxisFrame,
        margins: &mut CartesianLayerMargins,
        layer_height: f32,
    ) {
        let line = self.parts.line_thickness(context);
        let mut title_inset = 0.0;
        frame.title_size = 0.0;
        match (self.parts.title(context), self.parts.title_position) {
            (Some((text, component)), TitlePosition::Side) => {
                let height = layer_height as i32;
                frame.title_size = component
                    .bounds(context, &text, DefaultTextLayoutSize, height, TitleRotationDegrees, false)
                    .width();
            }
            // (over the line, its middle the line's)
            (Some((text, component)), TitlePosition::End) => {
                let width = context.canvas_size.width as i32;
                let width = component.bounds(context, &text, width, DefaultTextLayoutSize, 0.0, false).width();
                title_inset = (width + line) / 2.0;
            }
            (None, _) => {}
        }
        let outside = self.horizontal_label_position == HorizontalLabelPosition::Outside;
        let ticks = if outside { self.parts.outward_tick_length(context) } else { 0.0 };
        let beside_labels = ticks + frame.title_size + line;
        let width = match &self.parts.size {
            BaseAxisSize::Auto(min, max) => {
                let labels = if outside { self.max_label_width(context, layer_height, frame).ceil() } else { 0.0 };
                (labels + beside_labels).min(context.px(*max)).max(context.px(*min))
            }
            BaseAxisSize::Fixed(width) => context.px(*width),
            BaseAxisSize::Text(text) => self.parts.label_bounds(context, text, false).width().ceil() + beside_labels,
        };
        frame.max_label_width = outside.then(|| (width - beside_labels).max(0.0));
        let width = width.max(title_inset);
        match self.position {
            AxisPositionVertical::Start => margins.ensure_values_at_least(width, 0.0, 0.0, 0.0),
            AxisPositionVertical::End => margins.ensure_values_at_least(0.0, 0.0, width, 0.0),
        }
    }

    fn max_label_width(&self, context: &CartesianMeasuringContext, height: f32, frame: &AxisFrame) -> f32 {
        if self.parts.label.is_none() {
            return 0.0;
        }
        let label_height = frame.max_label_height;
        let placer = &self.item_placer;
        let values = placer.get_width_measurement_label_values(context, height, label_height, self.position);
        let width_of = |v: f64| {
            let text = format_for_axis(&*self.parts.value_formatter, context, v, Some(self.position));
            self.parts.label_bounds(context, &text, false).width()
        };
        values.into_iter().map(width_of).fold(0.0, f32::max)
    }

    // ---- Drawing ----

    /// How far its line goes past the layers, over and under them: what the lines there take.
    fn line_extensions(&self, context: &CartesianDrawingContext<'_, '_>) -> (f32, f32) {
        let tick = self.parts.tick_thickness(context);
        (if self.item_placer.get_shift_top_lines(context) { tick } else { 0.0 }, tick)
    }

    pub(crate) fn line_bounds(&self, context: &CartesianDrawingContext<'_, '_>, frame: &AxisFrame) -> Rect {
        let (line, b) = (self.parts.line_thickness(context), frame.bounds);
        let (top, bottom) = self.line_extensions(context);
        let left = if self.on_left(context) { b.right - line } else { b.left };
        Rect { left, top: b.top - top, right: left + line, bottom: b.bottom + bottom }
    }

    /// The middle of a line `thickness` px thick at `value`: under it, the greatest y's over it.
    fn line_y(&self, context: &CartesianDrawingContext<'_, '_>, frame: &AxisFrame, value: f64, thickness: f32) -> f32 {
        let range = context.ranges.get_y_range(Some(self.position));
        let over = value == range.max_y && self.item_placer.get_shift_top_lines(context);
        let y = frame.bounds.bottom - frame.bounds.height() * range.fraction(value);
        y + if over { -thickness } else { thickness } / 2.0
    }

    fn label_values(&self, context: &CartesianDrawingContext<'_, '_>, frame: &AxisFrame) -> Vec<f64> {
        let placer = &self.item_placer;
        placer.get_label_values(context, frame.bounds.height(), frame.max_label_height, self.position)
    }

    pub(crate) fn draw_under_layers(&self, context: &mut CartesianDrawingContext<'_, '_>, frame: &AxisFrame) {
        if let Some(guideline) = &self.parts.guideline {
            let (height, label_height) = (frame.bounds.height(), frame.max_label_height);
            let lines = self.item_placer.get_line_values(context, height, label_height, self.position);
            let lines = lines.unwrap_or_else(|| self.label_values(context, frame));
            let (layer, thickness) = (context.layer_bounds, self.parts.guideline_thickness(context));
            for value in lines {
                let y = self.line_y(context, frame, value, thickness);
                let half = thickness / 2.0;
                if frame.is_free(Rect { left: layer.left, top: y - half, right: layer.right, bottom: y + half }) {
                    guideline.draw_horizontal(&mut context.drawing(), layer.left, layer.right, y, 1.0);
                }
            }
        }
        if self.parts.line_drawing_order == LineDrawingOrder::UnderLayers {
            self.draw_line_and_ticks(context, frame);
        }
    }

    fn tick_left(&self, context: &CartesianDrawingContext<'_, '_>, frame: &AxisFrame) -> f32 {
        let (line, tick) = (self.parts.line_thickness(context), self.parts.tick_length(context));
        let left = self.on_left(context);
        let line_left = if left { frame.bounds.right - line } else { frame.bounds.left };
        match self.parts.tick_position {
            TickPosition::Cross => line_left - tick / 2.0,
            side if (side == TickPosition::Outside) == left => line_left - tick,
            _ => line_left,
        }
    }

    fn draw_line_and_ticks(&self, context: &mut CartesianDrawingContext<'_, '_>, frame: &AxisFrame) {
        if let Some(line) = &self.parts.line {
            let b = self.line_bounds(context, frame);
            line.draw_vertical(&mut context.drawing(), (b.left + b.right) / 2.0, b.top, b.bottom, 1.0);
        }
        if let Some(tick) = &self.parts.tick {
            let left = self.tick_left(context, frame);
            let right = left + self.parts.line_thickness(context) + self.parts.tick_length(context);
            let thickness = self.parts.tick_thickness(context);
            for value in self.label_values(context, frame) {
                let y = self.line_y(context, frame, value, thickness);
                tick.draw_horizontal(&mut context.drawing(), left, right, y, 1.0);
            }
        }
    }

    pub(crate) fn draw_over_layers(&self, context: &mut CartesianDrawingContext<'_, '_>, frame: &AxisFrame) {
        if self.parts.line_drawing_order == LineDrawingOrder::OverLayers {
            self.draw_line_and_ticks(context, frame);
        }
        if let Some(label) = &self.parts.label {
            self.draw_labels(context, frame, label);
        }
        let Some((text, component)) = self.parts.title(context) else { return };
        let (b, canvas) = (frame.bounds, context.canvas_size);
        let start = self.position == AxisPositionVertical::Start;
        match self.parts.title_position {
            TitlePosition::Side => {
                let at = (if self.on_left(context) { b.left } else { b.right }, b.center().y);
                let side = if start { PositionHorizontal::End } else { PositionHorizontal::Start };
                let rotation = if start { -TitleRotationDegrees } else { TitleRotationDegrees };
                let room = (DefaultTextLayoutSize as f32, b.height());
                draw_title(context, frame, component, text, at, side, PositionVertical::Center, room, rotation);
            }
            TitlePosition::End => {
                let line = self.line_bounds(context, frame);
                let lines = self.parts.line_thickness(context).max(self.parts.tick_thickness(context));
                let (position, label_height) = (self.vertical_label_position, frame.max_label_height);
                let margin = self.item_placer.get_top_layer_margin(context, position, label_height, lines);
                let at = ((line.left + line.right) / 2.0, b.top - margin);
                let room = (canvas.width, canvas.height);
                let (center, top) = (PositionHorizontal::Center, PositionVertical::Top);
                draw_title(context, frame, component, text, at, center, top, room, 0.0);
            }
        }
    }

    fn draw_labels(&self, context: &mut CartesianDrawingContext<'_, '_>, frame: &AxisFrame, label: &TextComponent) {
        let (tick, rotation) = (self.parts.tick_thickness(context), self.parts.label_rotation_degrees);
        let tick_left = self.tick_left(context, frame);
        let at_start = self.labels_at_start();
        let x = if at_start == context.is_ltr() {
            tick_left
        } else {
            tick_left + self.parts.line_thickness(context) + self.parts.tick_length(context)
        };
        let horizontal = if at_start { PositionHorizontal::Start } else { PositionHorizontal::End };
        let vertical = self.vertical_label_position;
        let offset = match vertical {
            PositionVertical::Top => -tick / 2.0,
            PositionVertical::Center => 0.0,
            PositionVertical::Bottom => tick / 2.0,
        };
        let room = frame.max_label_width;
        let room = room.unwrap_or_else(|| context.layer_bounds.width() / 2.0 - self.parts.tick_length(context));
        let room = room.ceil().max(0.0) as i32;
        for value in self.label_values(context, frame) {
            let y = self.line_y(context, frame, value, tick) + offset;
            let text = format_for_axis(&*self.parts.value_formatter, context, value, Some(self.position));
            // (inside, not over another axis)
            let free = self.horizontal_label_position == HorizontalLabelPosition::Outside || {
                let size = label.bounds(context, &text, room, DefaultTextLayoutSize, rotation, false);
                frame.is_free(beside(size, x, y, horizontal, vertical, context.is_ltr()))
            };
            if free {
                let height = DefaultTextLayoutSize;
                label.draw(&mut context.drawing(), text, x, y, horizontal, vertical, room, height, rotation);
            }
        }
    }
}

/// On the labels' side of the line.
fn default_tick_position(labels: HorizontalLabelPosition) -> TickPosition {
    match labels {
        HorizontalLabelPosition::Outside => TickPosition::Outside,
        HorizontalLabelPosition::Inside => TickPosition::Inside,
    }
}

/// An axis of y-values at the start (Vico's `VerticalAxis.rememberStart`): `None` for a part it shouldn't have.
///
/// Kotlin: `VerticalAxis.rememberStart(...)`
#[kompozable]
pub fn remember_start_axis(
    #[default(Some(remember_axis_line_component()))] line: Option<LineComponent>,
    #[default(Some(remember_axis_label_component()))] label: Option<TextComponent>,
    #[default(0.0)] label_rotation_degrees: f32,
    #[default(HorizontalLabelPosition::Outside)] horizontal_label_position: HorizontalLabelPosition,
    #[default(PositionVertical::Center)] vertical_label_position: PositionVertical,
    #[default(decimal_value_formatter())] value_formatter: Rc<dyn CartesianValueFormatter>,
    #[default(Some(remember_axis_tick_component()))] tick: Option<LineComponent>,
    #[default(Dp(4.0))] tick_length: Dp,
    #[default(Some(remember_axis_guideline_component()))] guideline: Option<LineComponent>,
    #[default(step_item_placer())] item_placer: Rc<dyn VerticalAxisItemPlacer>,
    #[default(auto_axis_size())] size: BaseAxisSize,
    #[default(None)] title_component: Option<TextComponent>,
    #[default(|_: &ExtraStore| None)] title: impl Fn(&ExtraStore) -> Option<AnnotatedString> + 'static,
    #[default(default_tick_position(*horizontal_label_position))] tick_position: TickPosition,
    #[default(LineDrawingOrder::UnderLayers)] line_drawing_order: LineDrawingOrder,
    #[default(TitlePosition::Side)] title_position: TitlePosition,
) -> VerticalAxis {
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
    remember_equal(VerticalAxis {
        position: AxisPositionVertical::Start,
        parts,
        horizontal_label_position,
        vertical_label_position,
        item_placer,
    })
}

/// An axis of y-values at the end (Vico's `VerticalAxis.rememberEnd`): `None` for a part it shouldn't have.
///
/// Kotlin: `VerticalAxis.rememberEnd(...)`
#[kompozable]
pub fn remember_end_axis(
    #[default(Some(remember_axis_line_component()))] line: Option<LineComponent>,
    #[default(Some(remember_axis_label_component()))] label: Option<TextComponent>,
    #[default(0.0)] label_rotation_degrees: f32,
    #[default(HorizontalLabelPosition::Outside)] horizontal_label_position: HorizontalLabelPosition,
    #[default(PositionVertical::Center)] vertical_label_position: PositionVertical,
    #[default(decimal_value_formatter())] value_formatter: Rc<dyn CartesianValueFormatter>,
    #[default(Some(remember_axis_tick_component()))] tick: Option<LineComponent>,
    #[default(Dp(4.0))] tick_length: Dp,
    #[default(Some(remember_axis_guideline_component()))] guideline: Option<LineComponent>,
    #[default(step_item_placer())] item_placer: Rc<dyn VerticalAxisItemPlacer>,
    #[default(auto_axis_size())] size: BaseAxisSize,
    #[default(None)] title_component: Option<TextComponent>,
    #[default(|_: &ExtraStore| None)] title: impl Fn(&ExtraStore) -> Option<AnnotatedString> + 'static,
    #[default(default_tick_position(*horizontal_label_position))] tick_position: TickPosition,
    #[default(LineDrawingOrder::UnderLayers)] line_drawing_order: LineDrawingOrder,
    #[default(TitlePosition::Side)] title_position: TitlePosition,
) -> VerticalAxis {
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
    remember_equal(VerticalAxis {
        position: AxisPositionVertical::End,
        parts,
        horizontal_label_position,
        vertical_label_position,
        item_placer,
    })
}
