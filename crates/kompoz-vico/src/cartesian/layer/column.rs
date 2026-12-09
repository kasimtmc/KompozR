//! Columns, side by side or stacked.

use super::line::update_ranges;
use super::{CartesianLayer, entries_in_view, save_opacity};
use crate::cartesian::axis::AxisPositionVertical;
use crate::cartesian::context::{CartesianDrawingContext, CartesianLayerDimensions, CartesianMeasuringContext};
use crate::cartesian::data::{
    CartesianChartRanges, CartesianLayerDrawingModelInterpolator, CartesianLayerModel, CartesianLayerRangeProvider,
    CartesianValueFormatter, ColumnCartesianLayerDrawingModel, ColumnCartesianLayerDrawingModelEntry,
    ColumnCartesianLayerModel, ColumnCartesianLayerModelEntry, DrawingEntries, SeriesKey, aggregate_range,
    auto_range_provider, column_drawing_model_interpolator, decimal_value_formatter, range_of,
};
use crate::cartesian::marker::{ColumnCartesianLayerMarkerTarget, ColumnCartesianLayerMarkerTargetColumn};
use crate::common::{
    DefaultTextLayoutSize, ExtraStore, ExtraStoreKey, LineComponent, PositionHorizontal, PositionVertical, SameValue,
    TextComponent, VicoFill, fill_color_at, interface_eq, parts_eq, remember_equal, vico_theme, x_key,
};
use kompoz_graphics::{Dp, Offset, Rect};
use kompoz_runtime::{kompozable, named, remember};
use kompoz_ui::graphics_context::ClipOp;
use std::collections::BTreeMap;
use std::rc::Rc;

// ---- Providers -------------------------------------------------------------------------------------------------------

/// Which column an entry has (Vico's `ColumnCartesianLayer.ColumnProvider`): by its series' place
/// ([`series_column_provider`]), or an app's own (a color by its value).
///
/// Kotlin: `ColumnCartesianLayer.ColumnProvider`
pub trait ColumnProvider {
    fn get_column(&self, entry: &ColumnCartesianLayerModelEntry, extra_store: &ExtraStore) -> LineComponent;
    /// The widest one a series has: room is made for it.
    fn get_widest_series_column(
        &self,
        series_key: &SeriesKey,
        series_index: i32,
        extra_store: &ExtraStore,
    ) -> LineComponent;
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(ColumnProvider, StackKeyProvider);

#[derive(PartialEq)]
struct SeriesColumnProvider(Vec<LineComponent>);

impl ColumnProvider for SeriesColumnProvider {
    fn get_column(&self, entry: &ColumnCartesianLayerModelEntry, _: &ExtraStore) -> LineComponent {
        self.0[entry.series_index as usize % self.0.len()].clone()
    }
    fn get_widest_series_column(&self, _: &SeriesKey, series_index: i32, _: &ExtraStore) -> LineComponent {
        self.0[series_index as usize % self.0.len()].clone()
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// Each series the next of `columns`, over again after the last (Vico's `ColumnCartesianLayer.ColumnProvider.series`).
///
/// Kotlin: `ColumnCartesianLayer.ColumnProvider.series(vararg columns: LineComponent)`
#[track_caller]
pub fn series_column_provider(columns: Vec<LineComponent>) -> Rc<dyn ColumnProvider> {
    assert!(!columns.is_empty(), "kompoz: ColumnProvider.series: at least one column");
    Rc::new(SeriesColumnProvider(columns))
}

/// Which stack a series is in (Vico's `fun interface ColumnCartesianLayer.StackKeyProvider`): series with the same key
/// are stacked, the stacks side by side in the order of their first series. [`GroupedStackKeyProvider`],
/// [`StackedStackKeyProvider`], or any closure `(series_key, series_index, extra_store) -> key`.
///
/// Kotlin: `ColumnCartesianLayer.StackKeyProvider`
pub trait StackKeyProvider {
    fn get_stack_key(&self, series_key: &SeriesKey, series_index: i32, extra_store: &ExtraStore) -> SeriesKey;
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

impl<F: Fn(&SeriesKey, i32, &ExtraStore) -> R, R: Into<SeriesKey>> StackKeyProvider for F {
    fn get_stack_key(&self, series_key: &SeriesKey, series_index: i32, extra_store: &ExtraStore) -> SeriesKey {
        self(series_key, series_index, extra_store).into()
    }
}

/// Each series' column of its own (Vico's `ColumnCartesianLayer.StackKeyProvider.Grouped`, the default).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct GroupedStackKeyProvider;

impl StackKeyProvider for GroupedStackKeyProvider {
    fn get_stack_key(&self, _: &SeriesKey, series_index: i32, _: &ExtraStore) -> SeriesKey {
        series_index.into()
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// All of them in one stack (Vico's `ColumnCartesianLayer.StackKeyProvider.Stacked`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct StackedStackKeyProvider;

impl StackKeyProvider for StackedStackKeyProvider {
    fn get_stack_key(&self, _: &SeriesKey, _: i32, _: &ExtraStore) -> SeriesKey {
        SeriesKey::Unit
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

impl dyn StackKeyProvider {
    pub const Grouped: GroupedStackKeyProvider = GroupedStackKeyProvider;
    pub const Stacked: StackedStackKeyProvider = StackedStackKeyProvider;
}

// ---- The layer -------------------------------------------------------------------------------------------------------

/// Columns (Vico's `ColumnCartesianLayer`): [`remember_column_cartesian_layer`].
#[derive(Clone, Debug)]
pub struct ColumnCartesianLayer {
    column_provider: Rc<dyn ColumnProvider>,
    group_spacing: Dp,
    stack_key_provider: Rc<dyn StackKeyProvider>,
    stack_spacing: Dp,
    data_label: Option<TextComponent>,
    data_label_position: PositionVertical,
    data_label_value_formatter: Rc<dyn CartesianValueFormatter>,
    data_label_rotation_degrees: f32,
    range_provider: Rc<dyn CartesianLayerRangeProvider>,
    vertical_axis_position: Option<AxisPositionVertical>,
    drawing_model_interpolator: Rc<dyn CartesianLayerDrawingModelInterpolator<ColumnCartesianLayerDrawingModel>>,
    drawing_model_key: ExtraStoreKey<ColumnCartesianLayerDrawingModel>,
}

parts_eq!(ColumnCartesianLayer {
    group_spacing, stack_spacing, data_label, data_label_position, data_label_rotation_degrees, vertical_axis_position;
    column_provider, stack_key_provider, data_label_value_formatter, range_provider, drawing_model_interpolator
});

/// A column layer.
#[allow(clippy::too_many_arguments)]
#[named(type)]
pub fn ColumnCartesianLayer(
    column_provider: Rc<dyn ColumnProvider>,
    #[default(Dp(16.0))] group_spacing: Dp,
    #[default(Rc::new(GroupedStackKeyProvider))] stack_key_provider: Rc<dyn StackKeyProvider>,
    #[default(Dp(8.0))] stack_spacing: Dp,
    #[default(None)] data_label: Option<TextComponent>,
    #[default(PositionVertical::Top)] data_label_position: PositionVertical,
    #[default(decimal_value_formatter())] data_label_value_formatter: Rc<dyn CartesianValueFormatter>,
    #[default(0.0)] data_label_rotation_degrees: f32,
    #[default(auto_range_provider())] range_provider: Rc<dyn CartesianLayerRangeProvider>,
    #[default(None)] vertical_axis_position: Option<AxisPositionVertical>,
    #[default(column_drawing_model_interpolator())] drawing_model_interpolator: Rc<
        dyn CartesianLayerDrawingModelInterpolator<ColumnCartesianLayerDrawingModel>,
    >,
    #[default(ExtraStoreKey::new())] drawing_model_key: ExtraStoreKey<ColumnCartesianLayerDrawingModel>,
) -> ColumnCartesianLayer {
    ColumnCartesianLayer {
        drawing_model_interpolator,
        drawing_model_key,
        column_provider,
        group_spacing,
        stack_key_provider,
        stack_spacing,
        data_label,
        data_label_position,
        data_label_value_formatter,
        data_label_rotation_degrees,
        range_provider,
        vertical_axis_position,
    }
}

fn column_model(model: &dyn CartesianLayerModel) -> &ColumnCartesianLayerModel {
    model.as_any().downcast_ref().expect("kompoz: ColumnCartesianLayer: a column model")
}

/// A stack: its series, how wide it is and where in its group it starts (px, not zoomed).
struct Stack {
    series: Vec<usize>,
    thickness: f32,
    offset: f32,
}

/// What is drawn at an x of a stack: its values and heights over 0 and under it.
#[derive(Default)]
struct StackAt {
    x: f64,
    top_y: f64,
    bottom_y: f64,
    top_height: f32,
    bottom_height: f32,
}

impl ColumnCartesianLayer {
    /// Each stack's series.
    fn stacked_series(&self, model: &ColumnCartesianLayerModel) -> Vec<Vec<usize>> {
        let extras = model.extra_store();
        let mut stacks: Vec<(SeriesKey, Vec<usize>)> = Vec::new();
        for (i, key) in model.series_keys().iter().enumerate() {
            let stack = self.stack_key_provider.get_stack_key(key, i as i32, &extras);
            match stacks.iter_mut().find(|s| s.0 == stack) {
                Some(s) => s.1.push(i),
                None => stacks.push((stack, vec![i])),
            }
        }
        stacks.into_iter().map(|s| s.1).collect()
    }

    /// The stacks of a group and its width.
    fn group(&self, context: &CartesianMeasuringContext, model: &ColumnCartesianLayerModel) -> (Vec<Stack>, f32) {
        let extras = model.extra_store();
        let mut width = 0.0;
        let mut stacks = Vec::new();
        for series in self.stacked_series(model) {
            let thickness_of = |&i: &usize| {
                let key = &model.series_keys()[i];
                context.px(self.column_provider.get_widest_series_column(key, i as i32, &extras).thickness)
            };
            let thickness = series.iter().map(thickness_of).fold(0.0, f32::max);
            if !stacks.is_empty() {
                width += context.px(self.stack_spacing);
            }
            stacks.push(Stack { series, thickness, offset: width });
            width += thickness;
        }
        (stacks, width)
    }

    fn draw_label(
        &self,
        context: &mut CartesianDrawingContext<'_, '_>,
        label: &TextComponent,
        value: f64,
        (x, y): (f32, f32),
        max_width: f32,
    ) {
        let max_width = max_width as i32;
        let formatter = &self.data_label_value_formatter;
        let text = formatter.format_annotated(context, value, self.vertical_axis_position);
        let (max_height, rotation) = (DefaultTextLayoutSize, self.data_label_rotation_degrees);
        let size = label.bounds(context, &text, max_width, max_height, rotation, false);
        let layer = context.layer_bounds;
        if x - size.width() / 2.0 > layer.right || x + size.width() / 2.0 < layer.left {
            return;
        }
        let position = self.data_label_position;
        let position = if value < 0.0 { position.flipped() } else { position };
        let position = position.in_bounds(layer, size.height(), y, 0.0);
        let center = PositionHorizontal::Center;
        label.draw(&mut context.drawing(), text, x, y, center, position, max_width, max_height, rotation);
    }
}

impl CartesianLayer for ColumnCartesianLayer {
    fn accepts(&self, model: &dyn CartesianLayerModel) -> bool {
        model.as_any().is::<ColumnCartesianLayerModel>()
    }

    fn draw(&self, context: &mut CartesianDrawingContext<'_, '_>, model: &dyn CartesianLayerModel) {
        let model = column_model(model);
        let (layer, dimensions, zoom) = (context.layer_bounds, context.layer_dimensions, context.zoom);
        let range = context.ranges.get_y_range(self.vertical_axis_position);
        let zero = layer.bottom - range.fraction(0.0) * layer.height();
        let (stacks, group_width) = self.group(context, model);
        let (min_x, max_x) = (context.ranges.min_x, context.ranges.max_x);
        context.scope.canvas().save();
        context.scope.canvas().clip_rect_ltrb(layer.left, layer.top, layer.right, layer.bottom, ClipOp::Intersect);
        let drawing = context.host_extra_store.get_or_null(self.drawing_model_key);
        let faded = save_opacity(context, drawing.as_ref().map_or(1.0, |d| d.opacity));
        let drawn_of = |key: &SeriesKey| -> Option<&DrawingEntries<ColumnCartesianLayerDrawingModelEntry>> {
            let d = drawing.as_ref()?;
            d.series_keys.iter().position(|k| k == key).map(|i| &d.entries[i])
        };
        let mut targets: BTreeMap<i64, ColumnCartesianLayerMarkerTarget> = BTreeMap::new();
        for (i, stack) in stacks.iter().enumerate() {
            let from_center = (stack.offset + (stack.thickness - group_width) / 2.0) * zoom;
            let start = context.content_start() + context.sign() * from_center;
            let mut drawn: BTreeMap<i64, StackAt> = BTreeMap::new();
            for &series in &stack.series {
                let entries = &model.series()[series];
                let series_drawn = drawn_of(&model.series_keys()[series]);
                for entry in &entries[entries_in_view(context, entries, |e| e.x)] {
                    if entry.y.is_nan() {
                        continue;
                    }
                    let height = match series_drawn.and_then(|d| d.get(entry.x)) {
                        Some(d) => d.height * layer.height(),
                        None => range.share(entry.y.abs()) * layer.height(),
                    };
                    let at = drawn.entry(x_key(entry.x)).or_insert(StackAt { x: entry.x, ..StackAt::default() });
                    let top = if entry.y >= 0.0 {
                        at.top_y += entry.y;
                        at.top_height += height;
                        zero - at.top_height
                    } else {
                        let top = zero + at.bottom_height;
                        at.bottom_y += entry.y;
                        at.bottom_height += height;
                        top
                    };
                    let column = self.column_provider.get_column(entry, &context.extra_store);
                    let x = start + context.x_offset(entry.x);
                    column.draw_vertical(&mut context.drawing(), x, top, top + height, zoom);
                    let canvas_x = context.content_start() + context.x_offset(entry.x);
                    if canvas_x >= layer.left - 0.5 && canvas_x <= layer.right + 0.5 {
                        let canvas_y = if entry.y >= 0.0 { top } else { top + height };
                        let half = context.px(column.thickness) * zoom / 2.0;
                        let area = Rect { left: x - half, top, right: x + half, bottom: top + height };
                        let color = fill_color_at(&column.fill, area, Offset::new(x, canvas_y));
                        let target = targets.entry(x_key(entry.x)).or_insert_with(|| {
                            ColumnCartesianLayerMarkerTarget { x: entry.x, canvas_x, columns: Vec::new() }
                        });
                        let column = ColumnCartesianLayerMarkerTargetColumn { entry: entry.clone(), canvas_y, color };
                        target.columns.push(column);
                    }
                }
            }
            let Some(label) = &self.data_label else { continue };
            for at in drawn.values() {
                let x = start + context.x_offset(at.x);
                let mut max_width = if stacks.len() == 1 {
                    dimensions.x_spacing
                } else {
                    let spacing = context.px(Dp(self.group_spacing.0.min(self.stack_spacing.0)));
                    (stack.thickness + spacing / 2.0) * zoom
                };
                if i == 0 && at.x == min_x {
                    max_width = max_width.min(2.0 * dimensions.start_padding());
                }
                if i == stacks.len() - 1 && at.x == max_x {
                    max_width = max_width.min(2.0 * dimensions.end_padding());
                }
                if at.top_y > 0.0 || at.bottom_y == 0.0 {
                    self.draw_label(context, label, at.top_y, (x, zero - at.top_height), max_width);
                }
                if at.bottom_y < 0.0 {
                    self.draw_label(context, label, at.bottom_y, (x, zero + at.bottom_height), max_width);
                }
            }
        }
        if faded {
            context.scope.canvas().restore();
        }
        context.scope.canvas().restore();
        for (_, target) in targets {
            context.add_marker_target(Rc::new(target));
        }
    }

    fn prepare_for_transformation(
        &self,
        model: Option<&dyn CartesianLayerModel>,
        ranges: &CartesianChartRanges,
        extra_store: &mut ExtraStore,
    ) {
        let new = model.map(|model| {
            let model = column_model(model);
            let range = ranges.get_y_range(self.vertical_axis_position);
            let entries = model.series().iter().map(|series| {
                let entries = series.iter().filter(|e| !e.y.is_nan());
                let entries =
                    entries.map(|e| (e.x, ColumnCartesianLayerDrawingModelEntry { height: range.share(e.y.abs()) }));
                DrawingEntries::new(entries.collect())
            });
            ColumnCartesianLayerDrawingModel {
                entries: entries.collect(),
                series_keys: model.series_keys().to_vec(),
                opacity: 1.0,
            }
        });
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
        let (_, group_width) = self.group(context, column_model(model));
        let padding = &context.layer_padding;
        dimensions.ensure_values_at_least(
            group_width + context.px(self.group_spacing),
            group_width / 2.0 + context.px(padding.scalable_start),
            group_width / 2.0 + context.px(padding.scalable_end),
            context.px(padding.unscalable_start),
            context.px(padding.unscalable_end),
        );
    }

    fn update_chart_ranges(&self, ranges: &mut CartesianChartRanges, model: &dyn CartesianLayerModel) {
        let data = column_model(model);
        // (the sums of a stack's values, a series' own where it is alone in its)
        let reach = |stack: Vec<usize>| {
            let entries = stack.iter().flat_map(|&i| data.series()[i].iter().map(|e| (e.x, e.y)));
            let (min, max) = if stack.len() == 1 { range_of(entries.map(|e| e.1)) } else { aggregate_range(entries) };
            [min, max]
        };
        let y = range_of(self.stacked_series(data).into_iter().flat_map(reach));
        update_ranges(ranges, &*self.range_provider, model, y, self.vertical_axis_position);
    }

    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// A column layer remembered for its values (Vico's `rememberColumnCartesianLayer`): by default 16 dp columns in the
/// theme's colors, the series' side by side (`stack_key_provider` stacks them). `group_spacing` is between the columns
/// of one x and the next's, `stack_spacing` between those of one x.
#[kompozable]
pub fn remember_column_cartesian_layer(
    #[default(theme_columns())] column_provider: Rc<dyn ColumnProvider>,
    #[default(Dp(16.0))] group_spacing: Dp,
    #[default(Rc::new(GroupedStackKeyProvider))] stack_key_provider: Rc<dyn StackKeyProvider>,
    #[default(Dp(8.0))] stack_spacing: Dp,
    #[default(None)] data_label: Option<TextComponent>,
    #[default(PositionVertical::Top)] data_label_position: PositionVertical,
    #[default(decimal_value_formatter())] data_label_value_formatter: Rc<dyn CartesianValueFormatter>,
    #[default(0.0)] data_label_rotation_degrees: f32,
    #[default(auto_range_provider())] range_provider: Rc<dyn CartesianLayerRangeProvider>,
    #[default(None)] vertical_axis_position: Option<AxisPositionVertical>,
    #[default(column_drawing_model_interpolator())] drawing_model_interpolator: Rc<
        dyn CartesianLayerDrawingModelInterpolator<ColumnCartesianLayerDrawingModel>,
    >,
) -> Rc<dyn CartesianLayer> {
    let drawing_model_key = remember(ExtraStoreKey::new);
    remember_equal::<Rc<dyn CartesianLayer>>(Rc::new(ColumnCartesianLayer {
        drawing_model_interpolator,
        drawing_model_key,
        column_provider,
        group_spacing,
        stack_key_provider,
        stack_spacing,
        data_label,
        data_label_position,
        data_label_value_formatter,
        data_label_rotation_degrees,
        range_provider,
        vertical_axis_position,
    }))
}

/// A 16 dp column in each of the theme's colors.
#[kompozable]
fn theme_columns() -> Rc<dyn ColumnProvider> {
    let colors = vico_theme().column_cartesian_layer_colors;
    let column = |color| LineComponent { thickness: Dp(16.0), ..LineComponent(VicoFill::from(color)) };
    series_column_provider(colors.into_iter().map(column).collect())
}
