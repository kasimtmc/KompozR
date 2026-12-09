//! Lines.

use super::{
    AreaFill, CartesianLayer, LineFill, LineInterpolator, SharpInterpolator, entries_in_view, save_opacity,
    single_line_fill,
};
use crate::cartesian::axis::AxisPositionVertical;
use crate::cartesian::context::{
    CartesianDrawingContext, CartesianLayerDimensions, CartesianLayerMargins, CartesianMeasuringContext,
};
use crate::cartesian::data::{
    CartesianChartRanges, CartesianLayerDrawingModelInterpolator, CartesianLayerModel, CartesianLayerRangeProvider,
    CartesianValueFormatter, DrawingEntries, LineCartesianLayerDrawingModel, LineCartesianLayerDrawingModelEntry,
    LineCartesianLayerModel, LineCartesianLayerModelEntry, SeriesKey, auto_range_provider, decimal_value_formatter,
    line_drawing_model_interpolator,
};
use crate::cartesian::marker::{LineCartesianLayerMarkerTarget, LineCartesianLayerMarkerTargetPoint};
use crate::common::{
    Component, DefaultTextLayoutSize, ExtraStore, ExtraStoreKey, PositionHorizontal, PositionVertical, SameValue,
    TextComponent, interface_eq, parts_eq, remember_equal, vico_theme,
};
use kompoz_graphics::{BlendMode, Color, Dp, Offset, Path, PathEffect, Rect, StrokeCap};
use kompoz_runtime::{KotlinProperties, kompozable, named, remember};
use kompoz_ui::draw::{Paint, PaintingStyle};
use kompoz_ui::graphics_context::ClipOp;
use std::rc::Rc;

// ---- Strokes ---------------------------------------------------------------------------------------------------------

/// How a line is drawn (Vico's `LineCartesianLayer.LineStroke`): [`continuous_stroke`], [`dashed_stroke`].
///
/// Kotlin: `LineCartesianLayer.LineStroke`
#[derive(Clone, Copy, PartialEq, Debug, KotlinProperties)]
pub struct LineStroke {
    pub thickness: Dp,
    pub cap: StrokeCap,
    /// The dashes' length and the gaps'.
    dashes: Option<(Dp, Dp)>,
}

/// A line without dashes (Vico's `LineCartesianLayer.LineStroke.Continuous`).
///
/// Kotlin: `LineCartesianLayer.LineStroke.Continuous(thickness: Dp = 2.dp, cap: StrokeCap = StrokeCap.Butt)`
#[named]
pub fn continuous_stroke(#[default(Dp(2.0))] thickness: Dp, #[default(StrokeCap::Butt)] cap: StrokeCap) -> LineStroke {
    LineStroke { thickness, cap, dashes: None }
}

/// A dashed line (Vico's `LineCartesianLayer.LineStroke.Dashed`).
///
/// Kotlin: `LineCartesianLayer.LineStroke.Dashed(thickness: Dp = 2.dp, cap: StrokeCap = StrokeCap.Butt, dashLength: Dp = 8.dp, gapLength: Dp = 4.dp)`
#[named]
pub fn dashed_stroke(
    #[default(Dp(2.0))] thickness: Dp,
    #[default(StrokeCap::Butt)] cap: StrokeCap,
    #[default(Dp(8.0))] dash_length: Dp,
    #[default(Dp(4.0))] gap_length: Dp,
) -> LineStroke {
    LineStroke { thickness, cap, dashes: Some((dash_length, gap_length)) }
}

// ---- Points ----------------------------------------------------------------------------------------------------------

/// What is drawn at a line's point (Vico's `LineCartesianLayer.Point`): a component `size` across.
///
/// Kotlin: `LineCartesianLayer.Point`
#[derive(Clone, Debug, KotlinProperties)]
pub struct LineCartesianLayerPoint {
    pub component: Rc<dyn Component>,
    pub size: Dp,
}

parts_eq!(LineCartesianLayerPoint { size; component });

/// A point.
///
/// Kotlin: `LineCartesianLayer.Point(component: Component, size: Dp = 8.dp)`
#[named(type)]
pub fn LineCartesianLayerPoint(component: Rc<dyn Component>, #[default(Dp(8.0))] size: Dp) -> LineCartesianLayerPoint {
    LineCartesianLayerPoint { component, size }
}

/// The points a line has (Vico's `LineCartesianLayer.PointProvider`): the same at each entry
/// ([`single_point_provider`]), or an app's own.
///
/// Kotlin: `LineCartesianLayer.PointProvider`
pub trait LinePointProvider {
    /// The point at `entry`, `None` for none.
    fn get_point(
        &self,
        entry: &LineCartesianLayerModelEntry,
        extra_store: &ExtraStore,
    ) -> Option<LineCartesianLayerPoint>;
    /// The largest one it gives: room is made for it.
    fn get_largest_point(&self, extra_store: &ExtraStore) -> Option<LineCartesianLayerPoint>;
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(LinePointProvider);

#[derive(PartialEq)]
struct SinglePointProvider(LineCartesianLayerPoint);

impl LinePointProvider for SinglePointProvider {
    fn get_point(&self, _: &LineCartesianLayerModelEntry, _: &ExtraStore) -> Option<LineCartesianLayerPoint> {
        Some(self.0.clone())
    }
    fn get_largest_point(&self, _: &ExtraStore) -> Option<LineCartesianLayerPoint> {
        Some(self.0.clone())
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// `point` at each entry (Vico's `LineCartesianLayer.PointProvider.single`).
///
/// Kotlin: `LineCartesianLayer.PointProvider.single(point: LineCartesianLayerPoint)`
#[named]
pub fn single_point_provider(point: LineCartesianLayerPoint) -> Rc<dyn LinePointProvider> {
    Rc::new(SinglePointProvider(point))
}

// ---- Lines -----------------------------------------------------------------------------------------------------------

/// A series' line (Vico's `LineCartesianLayer.Line`): its fill and stroke, the area under it, its points, how it goes
/// from one to the next, its data labels. [`remember_line`].
///
/// Kotlin: `LineCartesianLayer.Line`
#[derive(Clone, Debug, KotlinProperties)]
pub struct LineCartesianLayerLine {
    pub fill: Rc<dyn LineFill>,
    pub stroke: LineStroke,
    pub area_fill: Option<Rc<dyn AreaFill>>,
    pub point_provider: Option<Rc<dyn LinePointProvider>>,
    pub interpolator: Rc<dyn LineInterpolator>,
    pub data_label: Option<TextComponent>,
    pub data_label_position: PositionVertical,
    pub data_label_value_formatter: Rc<dyn CartesianValueFormatter>,
    pub data_label_rotation_degrees: f32,
}

parts_eq!(LineCartesianLayerLine {
    stroke, area_fill, point_provider, data_label, data_label_position, data_label_rotation_degrees;
    fill, interpolator, data_label_value_formatter
});

/// A line.
///
/// Kotlin: `LineCartesianLayer.Line(...)`
#[allow(clippy::too_many_arguments)]
#[named(type)]
pub fn LineCartesianLayerLine(
    fill: Rc<dyn LineFill>,
    #[default(continuous_stroke())] stroke: LineStroke,
    #[default(None)] area_fill: Option<Rc<dyn AreaFill>>,
    #[default(None)] point_provider: Option<Rc<dyn LinePointProvider>>,
    #[default(Rc::new(SharpInterpolator))] interpolator: Rc<dyn LineInterpolator>,
    #[default(None)] data_label: Option<TextComponent>,
    #[default(PositionVertical::Top)] data_label_position: PositionVertical,
    #[default(decimal_value_formatter())] data_label_value_formatter: Rc<dyn CartesianValueFormatter>,
    #[default(0.0)] data_label_rotation_degrees: f32,
) -> LineCartesianLayerLine {
    LineCartesianLayerLine {
        fill,
        stroke,
        area_fill,
        point_provider,
        interpolator,
        data_label,
        data_label_position,
        data_label_value_formatter,
        data_label_rotation_degrees,
    }
}

/// A line remembered for its values (Vico's `LineCartesianLayer.rememberLine`): by default in the theme's first color.
///
/// Kotlin: `LineCartesianLayer.rememberLine(...)`
#[kompozable]
pub fn remember_line(
    #[default(single_line_fill(vico_theme().line_cartesian_layer_colors.first().copied().unwrap_or(Color::Black)))]
    fill: Rc<dyn LineFill>,
    #[default(continuous_stroke())] stroke: LineStroke,
    #[default(None)] area_fill: Option<Rc<dyn AreaFill>>,
    #[default(None)] point_provider: Option<Rc<dyn LinePointProvider>>,
    #[default(Rc::new(SharpInterpolator))] interpolator: Rc<dyn LineInterpolator>,
    #[default(None)] data_label: Option<TextComponent>,
    #[default(PositionVertical::Top)] data_label_position: PositionVertical,
    #[default(decimal_value_formatter())] data_label_value_formatter: Rc<dyn CartesianValueFormatter>,
    #[default(0.0)] data_label_rotation_degrees: f32,
) -> LineCartesianLayerLine {
    remember_equal(LineCartesianLayerLine {
        fill,
        stroke,
        area_fill,
        point_provider,
        interpolator,
        data_label,
        data_label_position,
        data_label_value_formatter,
        data_label_rotation_degrees,
    })
}

/// Which line a series has (Vico's `LineCartesianLayer.LineProvider`): by its place ([`series_line_provider`]), or an
/// app's own.
///
/// Kotlin: `LineCartesianLayer.LineProvider`
pub trait LineProvider {
    fn get_line(&self, series_key: &SeriesKey, series_index: i32, extra_store: &ExtraStore) -> LineCartesianLayerLine;
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(LineProvider);

#[derive(PartialEq)]
struct SeriesLineProvider(Vec<LineCartesianLayerLine>);

impl LineProvider for SeriesLineProvider {
    fn get_line(&self, _: &SeriesKey, series_index: i32, _: &ExtraStore) -> LineCartesianLayerLine {
        self.0[series_index as usize % self.0.len()].clone()
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// Each series the next of `lines`, over again after the last (Vico's `LineCartesianLayer.LineProvider.series`).
///
/// Kotlin: `LineCartesianLayer.LineProvider.series(vararg lines: LineCartesianLayerLine)`
#[track_caller]
pub fn series_line_provider(lines: Vec<LineCartesianLayerLine>) -> Rc<dyn LineProvider> {
    assert!(!lines.is_empty(), "kompoz: LineProvider.series: at least one line");
    Rc::new(SeriesLineProvider(lines))
}

// ---- The layer -------------------------------------------------------------------------------------------------------

/// Lines, one for each series (Vico's `LineCartesianLayer`): [`remember_line_cartesian_layer`].
#[derive(Clone, Debug)]
pub struct LineCartesianLayer {
    line_provider: Rc<dyn LineProvider>,
    point_spacing: Dp,
    range_provider: Rc<dyn CartesianLayerRangeProvider>,
    vertical_axis_position: Option<AxisPositionVertical>,
    drawing_model_interpolator: Rc<dyn CartesianLayerDrawingModelInterpolator<LineCartesianLayerDrawingModel>>,
    drawing_model_key: ExtraStoreKey<LineCartesianLayerDrawingModel>,
}

parts_eq!(LineCartesianLayer {
    point_spacing, vertical_axis_position; line_provider, range_provider, drawing_model_interpolator
});

/// What draws a line layer's series: the drawing model as animated, each series' by its key.
type Drawn<'a> = Option<&'a DrawingEntries<LineCartesianLayerDrawingModelEntry>>;

/// A line layer.
#[named(type)]
pub fn LineCartesianLayer(
    line_provider: Rc<dyn LineProvider>,
    #[default(Dp(32.0))] point_spacing: Dp,
    #[default(auto_range_provider())] range_provider: Rc<dyn CartesianLayerRangeProvider>,
    #[default(None)] vertical_axis_position: Option<AxisPositionVertical>,
    #[default(line_drawing_model_interpolator())] drawing_model_interpolator: Rc<
        dyn CartesianLayerDrawingModelInterpolator<LineCartesianLayerDrawingModel>,
    >,
    #[default(ExtraStoreKey::new())] drawing_model_key: ExtraStoreKey<LineCartesianLayerDrawingModel>,
) -> LineCartesianLayer {
    LineCartesianLayer {
        line_provider,
        point_spacing,
        range_provider,
        vertical_axis_position,
        drawing_model_interpolator,
        drawing_model_key,
    }
}

fn line_model(model: &dyn CartesianLayerModel) -> &LineCartesianLayerModel {
    model.as_any().downcast_ref().expect("kompoz: LineCartesianLayer: a line model")
}

/// Its series' parts between the gaps.
fn runs(series: &[LineCartesianLayerModelEntry]) -> impl Iterator<Item = &[LineCartesianLayerModelEntry]> {
    series.split(|e| e.y.is_nan()).filter(|run| !run.is_empty())
}

impl LineCartesianLayer {
    fn lines(&self, model: &LineCartesianLayerModel) -> Vec<LineCartesianLayerLine> {
        let extras = model.extra_store();
        let keys = model.series_keys().iter().enumerate();
        keys.map(|(i, key)| self.line_provider.get_line(key, i as i32, &extras)).collect()
    }

    fn y(&self, context: &CartesianDrawingContext<'_, '_>, y: f64) -> f32 {
        let (layer, range) = (context.layer_bounds, context.ranges.get_y_range(self.vertical_axis_position));
        layer.bottom - range.fraction(y) * layer.height()
    }

    /// Where `entry` is drawn up and down: as its drawing model has it while a change is animated.
    fn entry_y(
        &self,
        context: &CartesianDrawingContext<'_, '_>,
        drawn: Drawn<'_>,
        entry: &LineCartesianLayerModelEntry,
    ) -> f32 {
        match drawn.and_then(|d| d.get(entry.x)) {
            Some(d) => context.layer_bounds.bottom - d.y * context.layer_bounds.height(),
            None => self.y(context, entry.y),
        }
    }

    /// The data as a drawing model (Vico's `toDrawingModel`): each y a fraction of the height.
    fn to_drawing_model(
        &self,
        model: &LineCartesianLayerModel,
        ranges: &CartesianChartRanges,
    ) -> LineCartesianLayerDrawingModel {
        let range = ranges.get_y_range(self.vertical_axis_position);
        let entries = model.series().iter().map(|series| {
            let entries = series.iter().filter(|e| !e.y.is_nan());
            DrawingEntries::new(
                entries.map(|e| (e.x, LineCartesianLayerDrawingModelEntry { y: range.fraction(e.y) })).collect(),
            )
        });
        LineCartesianLayerDrawingModel {
            entries: entries.collect(),
            series_keys: model.series_keys().to_vec(),
            opacity: 1.0,
            sweep_fraction: 1.0,
        }
    }

    /// A part of a line as a path: what is in view of it, and to the next points; all of it where it is dashed (its
    /// dashes stay where they are as it scrolls).
    fn run_path(
        &self,
        context: &CartesianDrawingContext<'_, '_>,
        line: &LineCartesianLayerLine,
        run: &[LineCartesianLayerModelEntry],
        drawn: Drawn<'_>,
    ) -> Path {
        let shown = if line.stroke.dashes.is_some() { 0..run.len() } else { entries_in_view(context, run, |e| e.x) };
        let mut path = Path::new();
        if shown.is_empty() {
            return path;
        }
        let padded = match line.interpolator.visible_padding() {
            Some(n) => {
                let n = n.max(0) as usize;
                shown.start.saturating_sub(n)..(shown.end + n).min(run.len())
            }
            None => 0..run.len(),
        };
        let start = context.content_start();
        let points: Vec<Offset> = run[padded.clone()]
            .iter()
            .map(|e| Offset::new(start + context.x_offset(e.x), self.entry_y(context, drawn, e)))
            .collect();
        let (first, last) = ((shown.start - padded.start) as i32, (shown.end - 1 - padded.start) as i32);
        line.interpolator.interpolate(context, &mut path, &points, first..=last);
        path
    }

    fn draw_line(
        &self,
        context: &mut CartesianDrawingContext<'_, '_>,
        line: &LineCartesianLayerLine,
        series: &[LineCartesianLayerModelEntry],
        drawn: Drawn<'_>,
    ) {
        let thickness = context.px(line.stroke.thickness);
        let half = thickness / 2.0;
        let mut whole = Path::new();
        for run in runs(series) {
            let path = self.run_path(context, line, run, drawn);
            if let Some(area) = line.area_fill.as_ref().filter(|_| run.len() > 1) {
                area.draw(context, &path, half, self.vertical_axis_position);
            }
            whole.add_path(&path, Offset::Zero);
        }
        if thickness <= 0.0 {
            return;
        }
        let path_effect = line
            .stroke
            .dashes
            .map(|(dash, gap)| PathEffect::dash_path_effect(&[context.px(dash), context.px(gap)], 0.0));
        let paint = |color: Color| Paint {
            color,
            style: PaintingStyle::Stroke,
            stroke_width: thickness,
            stroke_cap: line.stroke.cap,
            path_effect: path_effect.clone(),
            ..Paint::default()
        };
        if let Some(color) = line.fill.__color() {
            context.scope.canvas().draw_path(&whole, &paint(color));
            return;
        }
        // (the fill kept where the line is)
        let layer = context.layer_bounds;
        let area = Rect { top: layer.top - half, bottom: layer.bottom + half, ..layer };
        context.scope.canvas().save_layer(area, &Paint::default());
        context.scope.canvas().draw_path(&whole, &paint(Color::Black));
        context.scope.canvas().save_layer(area, &Paint { blend_mode: BlendMode::SrcIn, ..Paint::default() });
        line.fill.draw(context, half, self.vertical_axis_position);
        context.scope.canvas().restore();
        context.scope.canvas().restore();
    }

    /// The points in view a marker may point at, by x, in their lines' colors.
    fn add_marker_targets<'d>(
        &self,
        context: &mut CartesianDrawingContext<'_, '_>,
        model: &LineCartesianLayerModel,
        lines: &[LineCartesianLayerLine],
        drawn_of: &dyn Fn(&SeriesKey) -> Drawn<'d>,
    ) {
        let start = context.content_start();
        let layer = context.layer_bounds;
        let mut targets: std::collections::BTreeMap<i64, LineCartesianLayerMarkerTarget> = Default::default();
        for ((line, series), key) in lines.iter().zip(model.series()).zip(model.series_keys()) {
            let drawn = drawn_of(key);
            let half = context.px(line.stroke.thickness) / 2.0;
            for i in entries_in_view(context, series, |e| e.x) {
                let entry = &series[i];
                let canvas_x = start + context.x_offset(entry.x);
                if entry.y.is_nan() || canvas_x < layer.left - 0.5 || canvas_x > layer.right + 0.5 {
                    continue;
                }
                let canvas_y = self.entry_y(context, drawn, entry);
                let color =
                    line.fill.__color_at(context, Offset::new(canvas_x, canvas_y), half, self.vertical_axis_position);
                let target = targets
                    .entry(crate::common::x_key(entry.x))
                    .or_insert_with(|| LineCartesianLayerMarkerTarget { x: entry.x, canvas_x, points: Vec::new() });
                target.points.push(LineCartesianLayerMarkerTargetPoint { entry: entry.clone(), canvas_y, color });
            }
        }
        for (_, target) in targets {
            context.add_marker_target(Rc::new(target));
        }
    }

    fn draw_points_and_labels(
        &self,
        context: &mut CartesianDrawingContext<'_, '_>,
        line: &LineCartesianLayerLine,
        series: &[LineCartesianLayerModelEntry],
        drawn: Drawn<'_>,
    ) {
        if line.point_provider.is_none() && line.data_label.is_none() {
            return;
        }
        let start = context.content_start();
        for i in entries_in_view(context, series, |e| e.x) {
            let entry = &series[i];
            if entry.y.is_nan() {
                continue;
            }
            let (x, y) = (start + context.x_offset(entry.x), self.entry_y(context, drawn, entry));
            let point = line.point_provider.as_ref().and_then(|p| p.get_point(entry, &context.extra_store));
            let size = point.as_ref().map_or(0.0, |p| context.px(p.size));
            if let Some(point) = &point {
                let half = size / 2.0;
                point.component.draw(&mut context.drawing(), x - half, y - half, x + half, y + half);
            }
            let Some(label) = &line.data_label else { continue };
            let Some(max_width) = max_label_width(context, series, i) else { continue };
            let distance = context.px(line.stroke.thickness).max(size) / 2.0;
            let formatter = &line.data_label_value_formatter;
            let text = formatter.format_annotated(context, entry.y, self.vertical_axis_position);
            let (max_height, rotation) = (DefaultTextLayoutSize, line.data_label_rotation_degrees);
            let height = label.bounds(context, &text, max_width, max_height, rotation, false).height();
            let vertical = line.data_label_position.in_bounds(context.layer_bounds, height, y, distance);
            let y = match vertical {
                PositionVertical::Top => y - distance,
                PositionVertical::Center => y,
                PositionVertical::Bottom => y + distance,
            };
            let center = PositionHorizontal::Center;
            label.draw(&mut context.drawing(), text, x, y, center, vertical, max_width, max_height, rotation);
        }
    }
}

/// The room a label has at the `i`th entry: to the ones beside it, at the ends twice what is to the content's; none at
/// a content's very end.
fn max_label_width(
    context: &CartesianDrawingContext<'_, '_>,
    series: &[LineCartesianLayerModelEntry],
    i: usize,
) -> Option<i32> {
    let (r, d, x) = (&context.ranges, &context.layer_dimensions, series[i].x);
    let px = |x: f64| (x / r.x_step) as f32 * d.x_spacing;
    let to_start = 2.0 * (px(x - r.min_x) + d.start_padding());
    let to_end = 2.0 * (px(r.max_x - x) + d.end_padding());
    if to_start <= 0.0 || to_end <= 0.0 {
        return None;
    }
    let before = if i > 0 { px(x - series[i - 1].x) } else { to_start };
    let after = series.get(i + 1).map_or(to_end, |next| px(next.x - x));
    Some(before.min(after).min(to_start).min(to_end) as i32)
}

impl CartesianLayer for LineCartesianLayer {
    fn accepts(&self, model: &dyn CartesianLayerModel) -> bool {
        model.as_any().is::<LineCartesianLayerModel>()
    }

    fn draw(&self, context: &mut CartesianDrawingContext<'_, '_>, model: &dyn CartesianLayerModel) {
        // (over the layers' area by what it asked for)
        let mut margins = CartesianLayerMargins::default();
        self.update_layer_margins(context, &mut margins, &context.layer_dimensions, model);
        let layer = context.layer_bounds;
        let (top, bottom) = (layer.top - margins.top, layer.bottom + margins.bottom);
        context.scope.canvas().save();
        context.scope.canvas().clip_rect_ltrb(layer.left, top, layer.right, bottom, ClipOp::Intersect);
        let model = line_model(model);
        let drawing = context.host_extra_store.get_or_null(self.drawing_model_key);
        let sweep = drawing.as_ref().map_or(1.0, |d| d.sweep_fraction);
        if sweep < 1.0 {
            // (swept in from the content's start)
            let (left, right) = if context.is_ltr() {
                (layer.left, layer.left + sweep * layer.width())
            } else {
                (layer.right - sweep * layer.width(), layer.right)
            };
            context.scope.canvas().clip_rect_ltrb(left, top, right, bottom, ClipOp::Intersect);
        }
        let faded = save_opacity(context, drawing.as_ref().map_or(1.0, |d| d.opacity));
        let lines = self.lines(model);
        let drawn_of = |key: &SeriesKey| {
            let d = drawing.as_ref()?;
            d.series_keys.iter().position(|k| k == key).map(|i| &d.entries[i])
        };
        for ((line, series), key) in lines.iter().zip(model.series()).zip(model.series_keys()) {
            let drawn = drawn_of(key);
            self.draw_line(context, line, series, drawn);
            self.draw_points_and_labels(context, line, series, drawn);
        }
        if faded {
            context.scope.canvas().restore();
        }
        context.scope.canvas().restore();
        self.add_marker_targets(context, model, &lines, &drawn_of);
    }

    fn prepare_for_transformation(
        &self,
        model: Option<&dyn CartesianLayerModel>,
        ranges: &CartesianChartRanges,
        extra_store: &mut ExtraStore,
    ) {
        let new = model.map(|m| self.to_drawing_model(line_model(m), ranges));
        self.drawing_model_interpolator.set_models(extra_store.get_or_null(self.drawing_model_key), new);
    }

    fn transform(&self, extra_store: &mut ExtraStore, fraction: f32) {
        match self.drawing_model_interpolator.transform(fraction) {
            Some(drawing) => extra_store.set(self.drawing_model_key, drawing),
            None => extra_store.remove(self.drawing_model_key),
        }
    }

    fn update_dimensions(
        &self,
        context: &CartesianMeasuringContext,
        dimensions: &mut CartesianLayerDimensions,
        model: &dyn CartesianLayerModel,
    ) {
        let extras = model.extra_store();
        let point_size = |line: &LineCartesianLayerLine| {
            let point = line.point_provider.as_ref().and_then(|p| p.get_largest_point(&extras));
            point.map_or(0.0, |p| context.px(p.size))
        };
        let point = self.lines(line_model(model)).iter().map(point_size).fold(0.0, f32::max);
        let padding = &context.layer_padding;
        dimensions.ensure_values_at_least(
            point + context.px(self.point_spacing),
            context.px(padding.scalable_start),
            context.px(padding.scalable_end),
            point / 2.0 + context.px(padding.unscalable_start),
            point / 2.0 + context.px(padding.unscalable_end),
        );
    }

    fn update_chart_ranges(&self, ranges: &mut CartesianChartRanges, model: &dyn CartesianLayerModel) {
        let (mut min_y, mut max_y) = (model.min_y(), model.max_y());
        let data = line_model(model);
        for (line, series) in self.lines(data).iter().zip(data.series()) {
            for run in runs(series) {
                let y: Vec<f64> = run.iter().map(|e| e.y).collect();
                let (min, max) = line.interpolator.get_y_range(&y).into_inner();
                (min_y, max_y) = (min_y.min(min), max_y.max(max));
            }
        }
        update_ranges(ranges, &*self.range_provider, model, (min_y, max_y), self.vertical_axis_position);
    }

    fn update_layer_margins(
        &self,
        context: &CartesianMeasuringContext,
        margins: &mut CartesianLayerMargins,
        _: &CartesianLayerDimensions,
        model: &dyn CartesianLayerModel,
    ) {
        let extras = model.extra_store();
        let size = |line: &LineCartesianLayerLine| {
            let point = line.point_provider.as_ref().and_then(|p| p.get_largest_point(&extras));
            context.px(line.stroke.thickness).max(point.map_or(0.0, |p| context.px(p.size)))
        };
        let half = self.lines(line_model(model)).iter().map(size).fold(0.0, f32::max) / 2.0;
        margins.ensure_values_at_least(0.0, half, 0.0, half);
    }

    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// The values a layer's provider gives for its data's, in the chart's.
pub(super) fn update_ranges(
    ranges: &mut CartesianChartRanges,
    provider: &dyn CartesianLayerRangeProvider,
    model: &dyn CartesianLayerModel,
    (min_y, max_y): (f64, f64),
    position: Option<AxisPositionVertical>,
) {
    let (min_x, max_x, extras) = (model.min_x(), model.max_x(), model.extra_store());
    ranges.try_update(
        provider.get_min_x(min_x, max_x, &extras),
        provider.get_max_x(min_x, max_x, &extras),
        provider.get_min_y(min_y, max_y, &extras),
        provider.get_max_y(min_y, max_y, &extras),
        position,
    );
}

/// A line layer remembered for its values (Vico's `rememberLineCartesianLayer`): by default a line in each of the
/// theme's colors. `point_spacing` apart at least where the chart scrolls; where it doesn't, as far as its width
/// allows. `vertical_axis_position` gives it the y-values of that axis alone.
#[kompozable]
pub fn remember_line_cartesian_layer(
    #[default(theme_lines())] line_provider: Rc<dyn LineProvider>,
    #[default(Dp(32.0))] point_spacing: Dp,
    #[default(auto_range_provider())] range_provider: Rc<dyn CartesianLayerRangeProvider>,
    #[default(None)] vertical_axis_position: Option<AxisPositionVertical>,
    #[default(line_drawing_model_interpolator())] drawing_model_interpolator: Rc<
        dyn CartesianLayerDrawingModelInterpolator<LineCartesianLayerDrawingModel>,
    >,
) -> Rc<dyn CartesianLayer> {
    let drawing_model_key = remember(ExtraStoreKey::new);
    remember_equal::<Rc<dyn CartesianLayer>>(Rc::new(LineCartesianLayer {
        line_provider,
        point_spacing,
        range_provider,
        vertical_axis_position,
        drawing_model_interpolator,
        drawing_model_key,
    }))
}

/// A line in each of the theme's colors.
#[kompozable]
fn theme_lines() -> Rc<dyn LineProvider> {
    let colors = vico_theme().line_cartesian_layer_colors;
    series_line_provider(colors.into_iter().map(|color| LineCartesianLayerLine(single_line_fill(color))).collect())
}
