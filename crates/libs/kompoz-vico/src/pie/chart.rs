//! The pie chart (Vico's `PieChart`): its slices, their labels, its hole, laid out and drawn.

use super::model::{PieChartModel, PieChartModelEntry, PieValueFormatter, ValuePieValueFormatter};
use crate::common::{
    DefaultTextLayoutSize, DrawingContext, ExtraStore, Legend, MeasuringContext, PositionHorizontal, PositionVertical,
    SameValue, TextComponent, VicoFill, fill_paint, interface_eq, remember_equal, vico_theme,
};
use kompoz_graphics::{Color, Dp, Offset, Path, PathDirection, Rect};
use kompoz_runtime::{kompozable, named};
use kompoz_text::AnnotatedString;
use kompoz_ui::draw::{DrawScope, Paint, PaintingStyle};
use std::cell::Cell;
use std::fmt;
use std::ops::Deref;
use std::rc::Rc;

// ---- Contexts --------------------------------------------------------------------------------------------------------

/// What measuring a pie chart has (Vico's `PieChartMeasuringContext`): its data and the [`MeasuringContext`]'s
/// members.
#[derive(Clone)]
pub struct PieChartMeasuringContext {
    pub(crate) measuring: MeasuringContext,
    pub(crate) model: PieChartModel,
}

impl PieChartMeasuringContext {
    pub fn model(&self) -> PieChartModel {
        self.model.clone()
    }
}

impl Deref for PieChartMeasuringContext {
    type Target = MeasuringContext;
    fn deref(&self) -> &MeasuringContext {
        &self.measuring
    }
}

impl fmt::Debug for PieChartMeasuringContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PieChartMeasuringContext({:?})", self.model)
    }
}

/// What drawing one has (Vico's `PieChartDrawingContext`): where the chart is, and the measuring context's members.
pub struct PieChartDrawingContext<'a, 'b> {
    pub(crate) measuring: &'a PieChartMeasuringContext,
    pub(crate) scope: &'a mut DrawScope<'b>,
    pub(crate) chart_bounds: Rect,
}

impl<'b> PieChartDrawingContext<'_, 'b> {
    pub fn chart_bounds(&self) -> Rect {
        self.chart_bounds
    }
    /// The context components draw with.
    pub fn drawing(&mut self) -> DrawingContext<'_, 'b> {
        DrawingContext { measuring: &self.measuring.measuring, scope: &mut *self.scope }
    }
}

impl Deref for PieChartDrawingContext<'_, '_> {
    type Target = PieChartMeasuringContext;
    fn deref(&self) -> &PieChartMeasuringContext {
        self.measuring
    }
}

// ---- Sizes -----------------------------------------------------------------------------------------------------------

/// How large a pie is (Vico's `PieSize`): its radius in the room it has.
pub trait PieSize {
    fn get_radius(&self, context: &MeasuringContext, available_width: f32, available_height: f32) -> f32;
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(PieSize);

/// The pie's outer size (Vico's `PieSize.Outer`): [`FillPieSize`] (as large as it fits), [`fixed_outer_pie_size`].
///
/// Kotlin: `PieSize.Outer`
pub trait PieSizeOuter: PieSize {}

/// Its hole's size (Vico's `PieSize.Inner`): none ([`ZeroPieSize`], `PieSize.Inner.Zero`), [`fixed_inner_pie_size`].
///
/// Kotlin: `PieSize.Inner`
pub trait PieSizeInner: PieSize {}

impl PartialEq for dyn PieSizeOuter {
    fn eq(&self, o: &Self) -> bool {
        std::ptr::addr_eq(self, o) || crate::common::same(self.__same(), o.__same())
    }
}

impl PartialEq for dyn PieSizeInner {
    fn eq(&self, o: &Self) -> bool {
        std::ptr::addr_eq(self, o) || crate::common::same(self.__same(), o.__same())
    }
}

impl fmt::Debug for dyn PieSizeOuter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PieSize.Outer")
    }
}

impl fmt::Debug for dyn PieSizeInner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PieSize.Inner")
    }
}

/// As large as the room (Vico's `PieSize.Outer.Fill`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct FillPieSize;

impl PieSize for FillPieSize {
    fn get_radius(&self, _: &MeasuringContext, available_width: f32, available_height: f32) -> f32 {
        available_width.min(available_height) / 2.0
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

impl PieSizeOuter for FillPieSize {}

impl dyn PieSizeOuter {
    /// As large as the room (Vico's `PieSize.Outer.Fill`).
    pub const Fill: FillPieSize = FillPieSize;
}

/// `max_diameter` across at most.
#[derive(Clone, Copy, PartialEq, Debug)]
struct FixedPieSize(Dp);

impl PieSize for FixedPieSize {
    fn get_radius(&self, context: &MeasuringContext, available_width: f32, available_height: f32) -> f32 {
        available_width.min(available_height).min(context.px(self.0)) / 2.0
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

impl PieSizeOuter for FixedPieSize {}
impl PieSizeInner for FixedPieSize {}

#[track_caller]
fn fixed(max_diameter: Dp) -> FixedPieSize {
    assert!(max_diameter.0 >= 0.0, "kompoz: PieSize: the max diameter must be nonnegative");
    FixedPieSize(max_diameter)
}

/// A pie `max_diameter` across at most (Vico's `PieSize.Outer.fixed`).
///
/// Kotlin: `PieSize.Outer.fixed(maxDiameter: Dp)`
#[track_caller]
pub fn fixed_outer_pie_size(max_diameter: Dp) -> Rc<dyn PieSizeOuter> {
    Rc::new(fixed(max_diameter))
}

/// A hole `max_diameter` across at most (Vico's `PieSize.Inner.fixed`).
///
/// Kotlin: `PieSize.Inner.fixed(maxDiameter: Dp)`
#[track_caller]
pub fn fixed_inner_pie_size(max_diameter: Dp) -> Rc<dyn PieSizeInner> {
    Rc::new(fixed(max_diameter))
}

/// No hole (Vico's `PieSize.Inner.Zero`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ZeroPieSize;

impl PieSize for ZeroPieSize {
    fn get_radius(&self, _: &MeasuringContext, _: f32, _: f32) -> f32 {
        0.0
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

impl PieSizeInner for ZeroPieSize {}

impl dyn PieSizeInner {
    /// No hole (Vico's `PieSize.Inner.Zero`).
    pub const Zero: ZeroPieSize = ZeroPieSize;
}

// ---- Slices ----------------------------------------------------------------------------------------------------------

/// Room a slice's label needs beyond the pie's bounds, px.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct PieInsets {
    pub start: f32,
    pub top: f32,
    pub end: f32,
    pub bottom: f32,
}

impl PieInsets {
    fn max(self, o: PieInsets) -> PieInsets {
        PieInsets {
            start: self.start.max(o.start),
            top: self.top.max(o.top),
            end: self.end.max(o.end),
            bottom: self.bottom.max(o.bottom),
        }
    }
    fn largest_edge(&self) -> f32 {
        self.start.max(self.top).max(self.end).max(self.bottom)
    }
}

/// A slice's label (Vico's `PieChart.SliceLabel`): in the slice ([`inside_slice_label`]), or out of the pie, a line
/// to it ([`outside_slice_label`]).
///
/// Kotlin: `PieChart.SliceLabel`
#[derive(Clone, PartialEq, Debug)]
pub enum PieChartSliceLabel {
    Inside {
        text_component: TextComponent,
    },
    Outside {
        text_component: TextComponent,
        line_color: Color,
        line_width: Dp,
        angled_segment_length: Dp,
        horizontal_segment_length: Dp,
        max_width_to_bounds_ratio: f32,
    },
}

/// A label in the slice, in the middle of its ring (Vico's `PieChart.SliceLabel.Inside`).
///
/// Kotlin: `PieChart.SliceLabel.Inside(textComponent: TextComponent = TextComponent())`
#[named]
pub fn inside_slice_label(#[default(TextComponent())] text_component: TextComponent) -> PieChartSliceLabel {
    PieChartSliceLabel::Inside { text_component }
}

/// A label out of the pie, a line bent at `angled_segment_length` out to it and `horizontal_segment_length` across
/// (Vico's `PieChart.SliceLabel.Outside`). Panics for `max_width_to_bounds_ratio` 1 or more, as Vico throws.
///
/// Kotlin: `PieChart.SliceLabel.Outside(textComponent: TextComponent = TextComponent(), lineColor: Color = Color.Black, lineWidth: Dp = 1.dp, angledSegmentLength: Dp = 8.dp, horizontalSegmentLength: Dp = 12.dp, maxWidthToBoundsRatio: Float = 0.33f)`
#[named]
pub fn outside_slice_label(
    #[default(TextComponent())] text_component: TextComponent,
    #[default(Color::Black)] line_color: Color,
    #[default(Dp(1.0))] line_width: Dp,
    #[default(Dp(8.0))] angled_segment_length: Dp,
    #[default(Dp(12.0))] horizontal_segment_length: Dp,
    #[default(0.33)] max_width_to_bounds_ratio: f32,
) -> PieChartSliceLabel {
    assert!(
        max_width_to_bounds_ratio < 1.0,
        "kompoz: PieChart.SliceLabel.Outside: `maxWidthToBoundsRatio` must be below 1"
    );
    PieChartSliceLabel::Outside {
        text_component,
        line_color,
        line_width,
        angled_segment_length,
        horizontal_segment_length,
        max_width_to_bounds_ratio,
    }
}

fn polar(center: Offset, radius: f32, angle: f32) -> Offset {
    let radians = angle.to_radians();
    Offset::new(center.x + radians.cos() * radius, center.y + radians.sin() * radius)
}

/// The width a label inside a slice has (Vico's `getInsideLabelMaxWidth`).
fn inside_label_max_width(text_radius: f32, ring_thickness: f32, sweep_angle: f32) -> i32 {
    let width =
        if sweep_angle >= 180.0 { ring_thickness } else { 2.0 * text_radius * (sweep_angle.to_radians() / 2.0).sin() };
    (width as i32).max(0)
}

/// What is drawn faded by `opacity` until the restore.
fn save_opacity(scope: &mut DrawScope<'_>, opacity: f32) -> bool {
    if opacity >= 1.0 {
        return false;
    }
    let size = scope.size();
    let paint =
        Paint { color: kompoz_runtime::named_args!(Color::Black.copy(alpha = opacity.max(0.0))), ..Paint::default() };
    scope.canvas().save_layer(Rect::new(0.0, 0.0, size.width, size.height), &paint);
    true
}

impl PieChartSliceLabel {
    fn text_component(&self) -> &TextComponent {
        match self {
            PieChartSliceLabel::Inside { text_component } | PieChartSliceLabel::Outside { text_component, .. } => {
                text_component
            }
        }
    }

    fn outside_max_width(&self, chart_bounds: Rect) -> i32 {
        match self {
            PieChartSliceLabel::Outside { max_width_to_bounds_ratio, .. } => {
                ((chart_bounds.width() * max_width_to_bounds_ratio) as i32).max(0)
            }
            PieChartSliceLabel::Inside { .. } => 0,
        }
    }

    /// The bend of an outside label's line, and its end.
    fn outside_points(&self, context: &MeasuringContext, circle: Rect, angle: f32) -> (Offset, Offset) {
        let PieChartSliceLabel::Outside { angled_segment_length, horizontal_segment_length, .. } = self else {
            return (circle.center(), circle.center());
        };
        let bend = polar(circle.center(), circle.width() / 2.0 + context.px(*angled_segment_length), angle);
        let across = context.px(*horizontal_segment_length);
        let end = Offset::new(bend.x + if bend.x < circle.center().x { -across } else { across }, bend.y);
        (bend, end)
    }

    /// The room it needs beyond `chart_bounds` (Vico's `getInsets`).
    fn get_insets(
        &self,
        context: &MeasuringContext,
        chart_bounds: Rect,
        circle: Rect,
        angle: f32,
        label: &AnnotatedString,
    ) -> PieInsets {
        if let PieChartSliceLabel::Inside { .. } = self {
            return PieInsets::default();
        }
        let max_width = self.outside_max_width(chart_bounds);
        let text = self.text_component().bounds(context, label, max_width, DefaultTextLayoutSize, 0.0, false);
        let (_, point) = self.outside_points(context, circle, angle);
        let (half_width, half_height) = (text.width() / 2.0, text.height() / 2.0);
        PieInsets {
            start: (chart_bounds.left - (point.x - half_width)).max(0.0),
            top: (chart_bounds.top - (point.y - half_height)).max(0.0),
            end: (point.x + half_width - chart_bounds.right).max(0.0),
            bottom: (point.y + half_height - chart_bounds.bottom).max(0.0),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw(
        &self,
        context: &mut PieChartDrawingContext<'_, '_>,
        circle: Rect,
        hole_radius: f32,
        angle: f32,
        sweep_angle: f32,
        label: AnnotatedString,
        opacity: f32,
    ) {
        let chart_bounds = context.chart_bounds;
        match self {
            PieChartSliceLabel::Inside { text_component } => {
                let radius = circle.width() / 2.0;
                let text_radius = hole_radius + (radius - hole_radius) / 2.0;
                let point = polar(circle.center(), text_radius, angle);
                let max_width = inside_label_max_width(text_radius, radius - hole_radius, sweep_angle);
                if max_width <= 0 {
                    return;
                }
                let faded = save_opacity(context.scope, opacity);
                let center = (PositionHorizontal::Center, PositionVertical::Center);
                let max = DefaultTextLayoutSize;
                text_component.draw(
                    &mut context.drawing(),
                    label,
                    point.x,
                    point.y,
                    center.0,
                    center.1,
                    max_width,
                    max,
                    0.0,
                );
                if faded {
                    context.scope.canvas().restore();
                }
            }
            PieChartSliceLabel::Outside { text_component, line_color, line_width, .. } => {
                let start = polar(circle.center(), circle.width() / 2.0, angle);
                let (bend, end) = self.outside_points(context, circle, angle);
                let paint = Paint {
                    color: kompoz_runtime::named_args!(line_color.copy(alpha = line_color.alpha() * opacity)),
                    style: PaintingStyle::Stroke,
                    stroke_width: context.px(*line_width),
                    ..Paint::default()
                };
                context.scope.canvas().draw_line(start, bend, &paint);
                context.scope.canvas().draw_line(bend, end, &paint);
                let horizontal =
                    if end.x < circle.center().x { PositionHorizontal::Start } else { PositionHorizontal::End };
                let faded = save_opacity(context.scope, opacity);
                let max_width = self.outside_max_width(chart_bounds);
                let (vertical, max) = (PositionVertical::Center, DefaultTextLayoutSize);
                text_component.draw(
                    &mut context.drawing(),
                    label,
                    end.x,
                    end.y,
                    horizontal,
                    vertical,
                    max_width,
                    max,
                    0.0,
                );
                if faded {
                    context.scope.canvas().restore();
                }
            }
        }
    }
}

/// How a slice looks (Vico's `PieChart.Slice`): its fill, its outline, how far it is moved out from the center, its
/// label.
///
/// Kotlin: `PieChart.Slice`
#[derive(Clone, PartialEq, Debug)]
pub struct PieChartSlice {
    pub fill: VicoFill,
    pub stroke_fill: VicoFill,
    pub stroke_thickness: Dp,
    pub offset_from_center: Dp,
    pub label: Option<PieChartSliceLabel>,
}

/// A slice.
///
/// Kotlin: `PieChart.Slice(fill: Fill = Fill.Black, strokeFill: Fill = Fill.Transparent, strokeThickness: Dp = 0.dp, offsetFromCenter: Dp = 0.dp, label: PieChart.SliceLabel? = null)`
#[named(type)]
pub fn PieChartSlice(
    #[default(VicoFill::from(Color::Black))] fill: VicoFill,
    #[default(VicoFill::Transparent)] stroke_fill: VicoFill,
    #[default(Dp(0.0))] stroke_thickness: Dp,
    #[default(Dp(0.0))] offset_from_center: Dp,
    #[default(None)] label: Option<PieChartSliceLabel>,
) -> PieChartSlice {
    PieChartSlice { fill, stroke_fill, stroke_thickness, offset_from_center, label }
}

impl PieChartSlice {
    fn offset(&self, context: &MeasuringContext, angle: f32) -> Offset {
        polar(Offset::Zero, context.px(self.offset_from_center), angle)
    }

    fn draw(&self, scope: &mut DrawScope<'_>, density_px: f32, path: &Path, bounds: Rect, opacity: f32) {
        let faded = save_opacity(scope, opacity);
        scope.canvas().draw_path(path, &fill_paint(&self.fill, bounds));
        if self.stroke_thickness.0 > 0.0 && self.stroke_fill.color.alpha() > 0.0 {
            let paint = Paint {
                style: PaintingStyle::Stroke,
                stroke_width: self.stroke_thickness.0 * density_px,
                ..fill_paint(&self.stroke_fill, bounds)
            };
            scope.canvas().draw_path(path, &paint);
        }
        if faded {
            scope.canvas().restore();
        }
    }
}

/// Which slice a value has (Vico's `fun interface PieChart.SliceProvider`): by its place ([`series_slice_provider`]),
/// or any closure `(entry, index, extras) -> PieChartSlice`.
///
/// Kotlin: `PieChart.SliceProvider`
pub trait PieChartSliceProvider {
    fn get_slice(&self, entry: &PieChartModelEntry, index: i32, extra_store: &ExtraStore) -> PieChartSlice;
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(PieChartSliceProvider);

impl<F: Fn(&PieChartModelEntry, i32, &ExtraStore) -> PieChartSlice> PieChartSliceProvider for F {
    fn get_slice(&self, entry: &PieChartModelEntry, index: i32, extra_store: &ExtraStore) -> PieChartSlice {
        self(entry, index, extra_store)
    }
}

#[derive(PartialEq, Debug)]
struct SeriesSliceProvider(Vec<PieChartSlice>);

impl PieChartSliceProvider for SeriesSliceProvider {
    fn get_slice(&self, _: &PieChartModelEntry, index: i32, _: &ExtraStore) -> PieChartSlice {
        self.0[index as usize % self.0.len()].clone()
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// The `i`th value's slice `slices[i]`, repeated past the last (Vico's `PieChart.SliceProvider.series`). Panics for
/// none.
///
/// Kotlin: `PieChart.SliceProvider.series(slices: List<PieChart.Slice>)`
#[track_caller]
pub fn series_slice_provider(slices: Vec<PieChartSlice>) -> Rc<dyn PieChartSliceProvider> {
    assert!(!slices.is_empty(), "kompoz: PieChart.SliceProvider.series: at least one slice should be added");
    Rc::new(SeriesSliceProvider(slices))
}

/// [`series_slice_provider`] of slices given one by one (Kotlin's `series(a, b)`).
///
/// Kotlin: `PieChart.SliceProvider.series(vararg slices: PieChart.Slice)`
#[track_caller]
pub fn series_slice_provider_of(slices: Vec<PieChartSlice>) -> Rc<dyn PieChartSliceProvider> {
    series_slice_provider(slices)
}

// ---- Drawing models --------------------------------------------------------------------------------------------------

/// A slice as drawn: its angle, how opaque it and its label are.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct SliceInfo {
    pub degrees: f32,
    pub slice_opacity: f32,
    pub label_opacity: f32,
}

impl SliceInfo {
    fn lerp_from(&self, from: Option<&SliceInfo>, fraction: f32) -> SliceInfo {
        let old = from.map_or(0.0, |f| f.degrees);
        let opacity = match from {
            None => fraction,
            Some(f) if f.degrees == 0.0 => fraction,
            _ if self.degrees == 0.0 => 1.0 - fraction,
            _ => 1.0,
        };
        SliceInfo { degrees: old + (self.degrees - old) * fraction, slice_opacity: opacity, label_opacity: opacity }
    }
}

/// What a pie draws (Vico's `PieChartDrawingModel`): its slices.
#[derive(Clone, PartialEq, Debug, Default)]
pub(crate) struct PieChartDrawingModel {
    pub slices: Vec<SliceInfo>,
}

impl PieChartDrawingModel {
    pub(crate) fn of(model: &PieChartModel) -> PieChartDrawingModel {
        let sum = model.sum();
        let slices = model.entries().iter().map(|e| SliceInfo {
            degrees: if sum == 0.0 { 0.0 } else { e.value / sum * 360.0 },
            slice_opacity: 1.0,
            label_opacity: 1.0,
        });
        PieChartDrawingModel { slices: slices.collect() }
    }

    /// `fraction` of the way from `from` (Vico's `transform`): slices gone fade out.
    pub(crate) fn lerp_from(&self, from: Option<&PieChartDrawingModel>, fraction: f32) -> PieChartDrawingModel {
        let old = from.map_or(&[][..], |f| &f.slices[..]);
        let count = old.len().max(self.slices.len());
        let slices = (0..count).map(|i| match self.slices.get(i) {
            Some(new) => new.lerp_from(old.get(i), fraction),
            None => old[i].lerp_from(None, 1.0 - fraction),
        });
        PieChartDrawingModel { slices: slices.collect() }
    }
}

// ---- The chart -------------------------------------------------------------------------------------------------------

/// Where a pie was drawn: what the rotation gestures turn it about.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct PieGestureGeometry {
    pub center: Offset,
    pub outer_radius: f32,
    pub hole_radius: f32,
}

/// A pie chart (Vico's `PieChart`): [`remember_pie_chart`]; a [`PieChartHost`](crate::PieChartHost) shows it with
/// data. Cloning is cheap.
#[derive(Clone, Debug)]
pub struct PieChart {
    parts: Rc<PieParts>,
}

#[derive(Debug)]
struct PieParts {
    slice_provider: Rc<dyn PieChartSliceProvider>,
    spacing: Dp,
    outer_size: Rc<dyn PieSizeOuter>,
    inner_size: Rc<dyn PieSizeInner>,
    value_formatter: Rc<dyn PieValueFormatter>,
    legend: Option<Rc<dyn Legend>>,
    bounds: Cell<Rect>,
    gesture_geometry: Cell<PieGestureGeometry>,
}

impl PartialEq for PieParts {
    fn eq(&self, o: &Self) -> bool {
        self.spacing == o.spacing
            && *self.slice_provider == *o.slice_provider
            && *self.outer_size == *o.outer_size
            && *self.inner_size == *o.inner_size
            && *self.value_formatter == *o.value_formatter
            && match (&self.legend, &o.legend) {
                (Some(a), Some(b)) => **a == **b,
                (a, b) => a.is_none() && b.is_none(),
            }
    }
}

impl PartialEq for PieChart {
    fn eq(&self, o: &Self) -> bool {
        Rc::ptr_eq(&self.parts, &o.parts) || self.parts == o.parts
    }
}

/// A pie chart. Panics for a negative spacing, as Vico throws.
///
/// Kotlin: `PieChart(sliceProvider: PieChart.SliceProvider, spacing: Dp = 0.dp, outerSize: PieSize.Outer = PieSize.Outer.Fill, innerSize: PieSize.Inner = PieSize.Inner.Zero, valueFormatter: PieValueFormatter = PieValueFormatter.Value, legend: Legend? = null)`
#[named(type)]
pub fn PieChart(
    slice_provider: Rc<dyn PieChartSliceProvider>,
    #[default(Dp(0.0))] spacing: Dp,
    #[default(Rc::new(FillPieSize) as Rc<dyn PieSizeOuter>)] outer_size: Rc<dyn PieSizeOuter>,
    #[default(Rc::new(ZeroPieSize) as Rc<dyn PieSizeInner>)] inner_size: Rc<dyn PieSizeInner>,
    #[default(Rc::new(ValuePieValueFormatter) as Rc<dyn PieValueFormatter>)] value_formatter: Rc<dyn PieValueFormatter>,
    #[default(None)] legend: Option<Rc<dyn Legend>>,
) -> PieChart {
    new_pie_chart(slice_provider, spacing, outer_size, inner_size, value_formatter, legend)
}

#[track_caller]
fn new_pie_chart(
    slice_provider: Rc<dyn PieChartSliceProvider>,
    spacing: Dp,
    outer_size: Rc<dyn PieSizeOuter>,
    inner_size: Rc<dyn PieSizeInner>,
    value_formatter: Rc<dyn PieValueFormatter>,
    legend: Option<Rc<dyn Legend>>,
) -> PieChart {
    assert!(spacing.0 >= 0.0, "kompoz: PieChart: slice spacing must be nonnegative");
    PieChart {
        parts: Rc::new(PieParts {
            slice_provider,
            spacing,
            outer_size,
            inner_size,
            value_formatter,
            legend,
            bounds: Cell::new(Rect::Zero),
            gesture_geometry: Cell::new(PieGestureGeometry::default()),
        }),
    }
}

/// A slice's path: a sector or a ring's part, `center_offset` moving its tip (Vico's `createSlicePath`).
fn slice_path(circle: Rect, hole_radius: f32, start_angle: f32, sweep_angle: f32, center_offset: Offset) -> Path {
    let mut path = Path::new();
    let center = circle.center();
    let inner =
        Rect::new(center.x - hole_radius, center.y - hole_radius, center.x + hole_radius, center.y + hole_radius);
    if sweep_angle >= 360.0 {
        path.add_oval(circle, PathDirection::Clockwise);
        if hole_radius > 0.0 {
            path.add_oval(inner, PathDirection::CounterClockwise);
        }
        return path;
    }
    path.arc_to(circle, start_angle, sweep_angle, true);
    if hole_radius > 0.0 {
        path.arc_to(inner, start_angle + sweep_angle, -sweep_angle, false);
    } else {
        path.line_to(center.x + center_offset.x, center.y + center_offset.y);
    }
    path.close();
    path
}

/// A ring's part whose straight edges are `outer_trim` and `inner_trim` (degrees) in at each end: gaps of the same
/// width all along (Vico's `createParallelSlicePath`).
fn parallel_slice_path(
    circle: Rect,
    hole_radius: f32,
    start_angle: f32,
    sweep_angle: f32,
    outer_trim: f32,
    inner_trim: f32,
) -> Path {
    let mut path = Path::new();
    let center = circle.center();
    let outer_sweep = (sweep_angle - 2.0 * outer_trim).max(0.0);
    path.arc_to(circle, start_angle + outer_trim, outer_sweep, true);
    let inner_sweep = sweep_angle - 2.0 * inner_trim;
    if hole_radius > 0.0 && inner_sweep > 0.0 {
        let inner =
            Rect::new(center.x - hole_radius, center.y - hole_radius, center.x + hole_radius, center.y + hole_radius);
        path.arc_to(inner, start_angle + sweep_angle - inner_trim, -inner_sweep, false);
    } else {
        let sin_half = (sweep_angle / 2.0).to_radians().sin();
        let half_spacing = circle.width() / 2.0 * outer_trim.to_radians().sin();
        let tip = if sin_half > 0.0001 { half_spacing / sin_half } else { hole_radius };
        let tip = polar(center, tip, start_angle + sweep_angle / 2.0);
        path.line_to(tip.x, tip.y);
    }
    path.close();
    path
}

fn asin_degrees(value: f32) -> f32 {
    value.clamp(-1.0, 1.0).asin().to_degrees()
}

impl PieChart {
    pub fn slice_provider(&self) -> Rc<dyn PieChartSliceProvider> {
        self.parts.slice_provider.clone()
    }
    pub fn spacing(&self) -> Dp {
        self.parts.spacing
    }
    pub fn outer_size(&self) -> Rc<dyn PieSizeOuter> {
        self.parts.outer_size.clone()
    }
    pub fn inner_size(&self) -> Rc<dyn PieSizeInner> {
        self.parts.inner_size.clone()
    }
    pub fn legend(&self) -> Option<Rc<dyn Legend>> {
        self.parts.legend.clone()
    }
    /// Where it was last drawn (Vico's `bounds`).
    pub fn bounds(&self) -> Rect {
        self.parts.bounds.get()
    }

    pub(crate) fn gesture_geometry(&self) -> PieGestureGeometry {
        self.parts.gesture_geometry.get()
    }

    fn slice(&self, context: &PieChartMeasuringContext, index: usize) -> PieChartSlice {
        let entry = &context.model.entries()[index];
        self.parts.slice_provider.get_slice(entry, index as i32, &context.model.extra_store())
    }

    pub(crate) fn legend_height(&self, context: &PieChartMeasuringContext) -> f32 {
        self.parts.legend.as_ref().map_or(0.0, |l| l.get_height(context, context.canvas_size.width))
    }

    /// The pie's bounds in `available`, its slices' offsets in.
    fn circle_bounds(&self, context: &PieChartMeasuringContext, available: Rect) -> Rect {
        let max_offset = (0..context.model.entries().len())
            .map(|i| context.px(self.slice(context, i).offset_from_center))
            .fold(0.0, f32::max);
        let radius =
            (self.parts.outer_size.get_radius(context, available.width(), available.height()) - max_offset).max(0.0);
        let c = available.center();
        Rect::new(c.x - radius, c.y - radius, c.x + radius, c.y + radius)
    }

    /// The room the outside labels need over and under the pie (Vico's `getLabelInsets`).
    pub(crate) fn label_insets(&self, context: &PieChartMeasuringContext, chart_bounds: Rect) -> PieInsets {
        let circle = self.circle_bounds(context, chart_bounds);
        let mut insets = PieInsets::default();
        for (i, entry) in context.model.entries().iter().enumerate() {
            let slice = self.slice(context, i);
            let Some(label @ PieChartSliceLabel::Outside { .. }) = &slice.label else { continue };
            let text = self.parts.value_formatter.format(context, entry.value, i as i32);
            let at = |angle: f32| circle.translate(slice.offset(context, angle));
            let top = label.get_insets(context, chart_bounds, at(-90.0), -90.0, &text);
            let bottom = label.get_insets(context, chart_bounds, at(90.0), 90.0, &text);
            insets = insets.max(PieInsets { top: top.top, bottom: bottom.bottom, ..PieInsets::default() });
        }
        insets
    }

    /// The pie's bounds with room for the labels where they are (Vico's `getCircleBounds` fitting them).
    fn fitted_circle_bounds(
        &self,
        context: &PieChartDrawingContext<'_, '_>,
        drawing: &PieChartDrawingModel,
        start_angle: f32,
    ) -> Rect {
        let bounds = context.chart_bounds;
        let base = self.parts.outer_size.get_radius(context, bounds.width(), bounds.height());
        let c = bounds.center();
        let provisional = Rect::new(c.x - base, c.y - base, c.x + base, c.y + base);
        let (mut insets, mut angle, mut max_offset) = (PieInsets::default(), start_angle, 0.0f32);
        let sum = context.model.sum();
        for (i, entry) in context.model.entries().iter().enumerate() {
            let degrees = drawing.slices.get(i).map_or(entry.value / sum * 360.0, |s| s.degrees);
            let slice = self.slice(context, i);
            max_offset = max_offset.max(context.px(slice.offset_from_center));
            if let Some(label) = &slice.label {
                let text = self.parts.value_formatter.format(context, entry.value, i as i32);
                insets = insets.max(label.get_insets(context, bounds, provisional, angle + degrees / 2.0, &text));
            }
            angle += degrees;
        }
        let radius = (base - insets.largest_edge() - max_offset).max(0.0);
        Rect::new(c.x - radius, c.y - radius, c.x + radius, c.y + radius)
    }

    /// Draws its slices from `start_angle` (degrees, clockwise from 3 o'clock) and its legend (Vico's `draw`).
    pub(crate) fn draw(
        &self,
        context: &mut PieChartDrawingContext<'_, '_>,
        drawing: &PieChartDrawingModel,
        start_angle: f32,
        fit_labels_in_bounds: bool,
    ) {
        self.parts.bounds.set(context.chart_bounds);
        let circle = if fit_labels_in_bounds {
            self.fitted_circle_bounds(context, drawing, start_angle)
        } else {
            self.circle_bounds(context, context.chart_bounds)
        };
        let outer_radius = circle.width() / 2.0;
        let hole_radius = self.parts.inner_size.get_radius(context, circle.width(), circle.height());
        assert!(
            outer_radius > hole_radius || outer_radius == 0.0,
            "kompoz: PieChart: the outer size must be greater than the inner size"
        );
        let geometry = PieGestureGeometry { center: circle.center(), outer_radius, hole_radius };
        self.parts.gesture_geometry.set(geometry);
        let spacing = context.px(self.parts.spacing);
        let donut = hole_radius > 0.0;
        let outer_trim =
            if spacing > 0.0 && outer_radius > 0.0 { asin_degrees(spacing / 2.0 / outer_radius) } else { 0.0 };
        let inner_trim = if donut && spacing > 0.0 { asin_degrees(spacing / 2.0 / hole_radius) } else { 0.0 };
        let spacing_degrees = if outer_radius > 0.0 { (spacing / outer_radius).to_degrees() * 2.0 } else { 0.0 };
        let density = context.px(Dp(1.0));
        let measuring = context.measuring;
        let sum = measuring.model.sum();
        let mut angle = start_angle;
        for (i, entry) in measuring.model.entries().iter().enumerate() {
            let info = drawing.slices.get(i);
            let degrees = info.map_or(if sum == 0.0 { 0.0 } else { entry.value / sum * 360.0 }, |s| s.degrees);
            let slice = self.slice(context, i);
            let center_angle = angle + degrees / 2.0;
            let bounds = circle.translate(slice.offset(context, center_angle));
            let (sweep, path) = if donut && degrees < 360.0 {
                let sweep = (degrees - 2.0 * outer_trim).max(0.0);
                (
                    sweep,
                    (sweep > 0.0)
                        .then(|| parallel_slice_path(bounds, hole_radius, angle, degrees, outer_trim, inner_trim)),
                )
            } else {
                let sweep = (degrees - spacing_degrees).max(0.0);
                let tip = if spacing <= 0.0 || degrees >= 360.0 {
                    Offset::Zero
                } else {
                    let sin_half = (degrees / 2.0).to_radians().sin();
                    if sin_half <= 0.001 { Offset::Zero } else { polar(Offset::Zero, spacing / sin_half, center_angle) }
                };
                let start = angle + spacing_degrees / 2.0;
                (sweep, (sweep > 0.0).then(|| slice_path(bounds, hole_radius, start, sweep, tip)))
            };
            if let Some(path) = path {
                slice.draw(context.scope, density, &path, bounds, info.map_or(1.0, |s| s.slice_opacity));
                if let Some(label) = &slice.label {
                    let text = self.parts.value_formatter.format(context, entry.value, i as i32);
                    let opacity = info.map_or(1.0, |s| s.label_opacity);
                    label.draw(context, bounds, hole_radius, center_angle, sweep, text, opacity);
                }
            }
            angle += degrees;
        }
        if let Some(legend) = &self.parts.legend {
            legend.draw(&mut context.drawing());
        }
    }
}

/// The theme's colors' slices.
#[kompozable]
fn theme_slices() -> Rc<dyn PieChartSliceProvider> {
    let colors = vico_theme().pie_chart_colors;
    series_slice_provider(
        colors.into_iter().map(|color| PieChartSlice { fill: VicoFill::from(color), ..PieChartSlice() }).collect(),
    )
}

/// A pie chart remembered for its values (Vico's `rememberPieChart`): by default a slice in each of the theme's colors,
/// as large as the room, without a hole; `spacing` between the slices; `value_formatter` writes the labels; `legend`
/// under it.
///
/// Kotlin: `rememberPieChart(sliceProvider: PieChart.SliceProvider = …, spacing: Dp = 0.dp, outerSize: PieSize.Outer = PieSize.Outer.Fill, innerSize: PieSize.Inner = PieSize.Inner.Zero, valueFormatter: PieValueFormatter = PieValueFormatter.Value, legend: Legend? = null)`
#[kompozable]
pub fn remember_pie_chart(
    #[default(theme_slices())] slice_provider: Rc<dyn PieChartSliceProvider>,
    #[default(Dp(0.0))] spacing: Dp,
    #[default(Rc::new(FillPieSize) as Rc<dyn PieSizeOuter>)] outer_size: Rc<dyn PieSizeOuter>,
    #[default(Rc::new(ZeroPieSize) as Rc<dyn PieSizeInner>)] inner_size: Rc<dyn PieSizeInner>,
    #[default(Rc::new(ValuePieValueFormatter) as Rc<dyn PieValueFormatter>)] value_formatter: Rc<dyn PieValueFormatter>,
    #[default(None)] legend: Option<Rc<dyn Legend>>,
) -> PieChart {
    remember_equal(new_pie_chart(slice_provider, spacing, outer_size, inner_size, value_formatter, legend))
}
