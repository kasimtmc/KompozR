//! What lines and the areas under them are painted with.

use crate::cartesian::axis::AxisPositionVertical;
use crate::cartesian::context::CartesianDrawingContext;
use crate::cartesian::data::SeriesValue;
use crate::common::{
    ExtraLambda, ExtraStore, Lambda, SameValue, VicoFill, extra_lambda, fill_color_at, fill_paint, interface_eq,
};
use kompoz_graphics::{Brush, Color, Offset, Path, Rect, TileMode, lerp_color};
use kompoz_runtime::named;
use kompoz_ui::draw::Paint;
use kompoz_ui::graphics_context::ClipOp;
use std::rc::Rc;

/// What a line is painted with (Vico's `LineCartesianLayer.LineFill`): one fill ([`single_line_fill`]), two split at a
/// y ([`double_line_fill`]), colors by y ([`color_scale_line_fill`]), or an app's own.
///
/// Kotlin: `LineCartesianLayer.LineFill`
pub trait LineFill {
    /// Fills the layers' area, `half_line_thickness` (px) more over and under it: what of it is on the line shows.
    fn draw(
        &self,
        context: &mut CartesianDrawingContext<'_, '_>,
        half_line_thickness: f32,
        vertical_axis_position: Option<AxisPositionVertical>,
    );
    /// The one color it is everywhere, where it is.
    #[doc(hidden)]
    fn __color(&self) -> Option<Color> {
        None
    }
    /// Its color at `point` (px on the canvas): what a marker shows a point in (black where it doesn't say).
    #[doc(hidden)]
    fn __color_at(
        &self,
        context: &CartesianDrawingContext<'_, '_>,
        point: Offset,
        half_line_thickness: f32,
        vertical_axis_position: Option<AxisPositionVertical>,
    ) -> Color {
        let _ = (context, point, half_line_thickness, vertical_axis_position);
        self.__color().unwrap_or(Color::Black)
    }
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

/// What the area between a line and a y is painted with (Vico's `LineCartesianLayer.AreaFill`): one fill
/// ([`single_area_fill`]), two split at a y ([`double_area_fill`]), colors by y ([`color_scale_area_fill`]), or an
/// app's own.
///
/// Kotlin: `LineCartesianLayer.AreaFill`
pub trait AreaFill {
    /// Fills the area under (or over) `line_path`, one part of a line with gaps.
    fn draw(
        &self,
        context: &mut CartesianDrawingContext<'_, '_>,
        line_path: &Path,
        half_line_thickness: f32,
        vertical_axis_position: Option<AxisPositionVertical>,
    );
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(LineFill, AreaFill);

type SplitY = ExtraLambda<f64>;

fn split_y_lambda(f: impl Fn(&ExtraStore) -> SeriesValue + 'static) -> SplitY {
    extra_lambda(move |extras| f(extras).to_double())
}

/// Where the split is on the canvas, under the line there.
fn canvas_split_y(
    context: &CartesianDrawingContext<'_, '_>,
    split_y: &SplitY,
    half_line_thickness: f32,
    position: Option<AxisPositionVertical>,
) -> f32 {
    let (layer, range) = (context.layer_bounds, context.ranges.get_y_range(position));
    let y = layer.bottom - range.fraction((split_y.f)(&context.extra_store)) * layer.height();
    y.ceil().clamp(layer.top, layer.bottom) + half_line_thickness.ceil()
}

// ---- Color scales ----------------------------------------------------------------------------------------------------

/// What a color scale's block gives colors in (Vico's `ColorScaleScope`): `Color.Red at 30`.
pub struct ColorScaleScope {
    extra_store: ExtraStore,
    entries: Vec<(f64, Color)>,
}

impl ColorScaleScope {
    /// The chart's extras.
    pub fn extra_store(&self) -> ExtraStore {
        self.extra_store.clone()
    }

    /// `color` at the y `value`, blended with the next ones' between them (Vico's `color at value`).
    pub fn at(&mut self, color: Color, value: impl Into<SeriesValue>) {
        let value = value.into().to_double();
        self.entries.retain(|e| e.0 != value);
        self.entries.push((value, color));
    }
}

#[derive(Clone, PartialEq)]
struct ColorScale {
    vertical_axis_position: Option<AxisPositionVertical>,
    colors: Lambda<dyn Fn(&mut ColorScaleScope)>,
}

impl ColorScale {
    fn new<F: Fn(&mut ColorScaleScope) + 'static>(position: Option<AxisPositionVertical>, colors: F) -> ColorScale {
        ColorScale { vertical_axis_position: position, colors: Lambda::new::<F>(Rc::new(colors), None) }
    }

    /// Its color at the canvas's `y`.
    fn color_at(&self, context: &CartesianDrawingContext<'_, '_>, y: f32) -> Color {
        let mut scope = ColorScaleScope { extra_store: context.extra_store.clone(), entries: Vec::new() };
        (self.colors.f)(&mut scope);
        scope.entries.sort_by(|a, b| b.0.total_cmp(&a.0));
        let (layer, range) = (context.layer_bounds, context.ranges.get_y_range(self.vertical_axis_position));
        let at: Vec<(f32, Color)> =
            scope.entries.iter().map(|&(v, c)| (layer.bottom - range.fraction(v) * layer.height(), c)).collect();
        let Some(&(first_y, first)) = at.first() else { return Color::Transparent };
        if y <= first_y {
            return first;
        }
        for pair in at.windows(2) {
            let ((a_y, a), (b_y, b)) = (pair[0], pair[1]);
            if y <= b_y {
                let f = if b_y > a_y { (y - a_y) / (b_y - a_y) } else { 1.0 };
                return lerp_color(a, b, f);
            }
        }
        at[at.len() - 1].1
    }

    /// Its colors on the canvas, from the greatest value's down.
    fn paint(&self, context: &CartesianDrawingContext<'_, '_>) -> Paint {
        let mut scope = ColorScaleScope { extra_store: context.extra_store.clone(), entries: Vec::new() };
        (self.colors.f)(&mut scope);
        scope.entries.sort_by(|a, b| b.0.total_cmp(&a.0));
        let (layer, range) = (context.layer_bounds, context.ranges.get_y_range(self.vertical_axis_position));
        let y = |value: f64| layer.bottom - range.fraction(value) * layer.height();
        let [(first, color), .., (last, _)] = scope.entries[..] else {
            let color = scope.entries.first().map_or(Color::Transparent, |e| e.1);
            return Paint { color, ..Paint::default() };
        };
        let (top, bottom) = (y(first), y(last));
        if bottom <= top {
            return Paint { color, ..Paint::default() };
        }
        let stops: Vec<(f32, Color)> =
            scope.entries.iter().map(|&(v, c)| (((y(v) - top) / (bottom - top)).clamp(0.0, 1.0), c)).collect();
        let (start, end) = (Offset::new(0.0, top), Offset::new(0.0, bottom));
        let brush = Brush::linear_gradient_stops(&stops, start, end, TileMode::Clamp);
        Paint { shader: Some(brush.create_shader(context.canvas_size)), ..Paint::default() }
    }
}

// ---- Lines -----------------------------------------------------------------------------------------------------------

#[derive(PartialEq)]
struct SingleLineFill(VicoFill);

/// The layers' area and half a line over and under it.
fn line_area(context: &CartesianDrawingContext<'_, '_>, half: f32) -> Rect {
    let layer = context.layer_bounds;
    Rect { top: layer.top - half, bottom: layer.bottom + half, ..layer }
}

impl LineFill for SingleLineFill {
    fn draw(
        &self,
        context: &mut CartesianDrawingContext<'_, '_>,
        half_line_thickness: f32,
        _: Option<AxisPositionVertical>,
    ) {
        let area = line_area(context, half_line_thickness);
        context.scope.canvas().draw_rect(area, &fill_paint(&self.0, area));
    }
    fn __color(&self) -> Option<Color> {
        self.0.brush.is_none().then_some(self.0.color)
    }
    fn __color_at(
        &self,
        context: &CartesianDrawingContext<'_, '_>,
        point: Offset,
        half_line_thickness: f32,
        _: Option<AxisPositionVertical>,
    ) -> Color {
        fill_color_at(&self.0, line_area(context, half_line_thickness), point)
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// A line of one fill (Vico's `LineCartesianLayer.LineFill.single`).
///
/// Kotlin: `LineCartesianLayer.LineFill.single(fill: VicoFill)`
#[named]
pub fn single_line_fill(fill: impl Into<VicoFill>) -> Rc<dyn LineFill> {
    Rc::new(SingleLineFill(fill.into()))
}

#[derive(PartialEq)]
struct DoubleLineFill {
    top_fill: VicoFill,
    bottom_fill: VicoFill,
    split_y: SplitY,
}

impl LineFill for DoubleLineFill {
    fn draw(
        &self,
        context: &mut CartesianDrawingContext<'_, '_>,
        half_line_thickness: f32,
        vertical_axis_position: Option<AxisPositionVertical>,
    ) {
        let split = canvas_split_y(context, &self.split_y, half_line_thickness, vertical_axis_position);
        let area = line_area(context, half_line_thickness);
        for (fill, r) in
            [(&self.top_fill, Rect { bottom: split, ..area }), (&self.bottom_fill, Rect { top: split, ..area })]
        {
            if !r.is_empty() {
                context.scope.canvas().draw_rect(r, &fill_paint(fill, r));
            }
        }
    }
    fn __color_at(
        &self,
        context: &CartesianDrawingContext<'_, '_>,
        point: Offset,
        half_line_thickness: f32,
        vertical_axis_position: Option<AxisPositionVertical>,
    ) -> Color {
        let split = canvas_split_y(context, &self.split_y, half_line_thickness, vertical_axis_position);
        let area = line_area(context, half_line_thickness);
        if point.y < split {
            fill_color_at(&self.top_fill, Rect { bottom: split, ..area }, point)
        } else {
            fill_color_at(&self.bottom_fill, Rect { top: split, ..area }, point)
        }
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// A line of `top_fill` over `split_y` and of `bottom_fill` under it (Vico's `LineCartesianLayer.LineFill.double`).
///
/// Kotlin: `LineCartesianLayer.LineFill.double(topFill: VicoFill, bottomFill: VicoFill, splitY: (ExtraStore) -> SeriesValue = { 0 })`
#[named]
pub fn double_line_fill(
    top_fill: impl Into<VicoFill>,
    bottom_fill: impl Into<VicoFill>,
    #[default(|_: &ExtraStore| 0.into())] split_y: impl Fn(&ExtraStore) -> SeriesValue + 'static,
) -> Rc<dyn LineFill> {
    let (top_fill, bottom_fill) = (top_fill.into(), bottom_fill.into());
    Rc::new(DoubleLineFill { top_fill, bottom_fill, split_y: split_y_lambda(split_y) })
}

#[derive(PartialEq)]
struct ColorScaleLineFill(ColorScale);

impl LineFill for ColorScaleLineFill {
    fn draw(
        &self,
        context: &mut CartesianDrawingContext<'_, '_>,
        half_line_thickness: f32,
        _: Option<AxisPositionVertical>,
    ) {
        let (area, paint) = (line_area(context, half_line_thickness), self.0.paint(context));
        context.scope.canvas().draw_rect(area, &paint);
    }
    fn __color_at(
        &self,
        context: &CartesianDrawingContext<'_, '_>,
        point: Offset,
        _: f32,
        _: Option<AxisPositionVertical>,
    ) -> Color {
        self.0.color_at(context, point.y)
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// A line whose color is its y's (Vico's `LineCartesianLayer.LineFill.colorScale`): `colors` gives colors to y-values,
/// the others blended between them.
///
/// Kotlin: `LineCartesianLayer.LineFill.colorScale(verticalAxisPosition: AxisPositionVertical? = null, colors: ColorScaleScope.() -> Unit)`
#[named]
pub fn color_scale_line_fill(
    #[default(None)] vertical_axis_position: Option<AxisPositionVertical>,
    colors: impl Fn(&mut ColorScaleScope) + 'static,
) -> Rc<dyn LineFill> {
    Rc::new(ColorScaleLineFill(ColorScale::new(vertical_axis_position, colors)))
}

// ---- Areas -----------------------------------------------------------------------------------------------------------

/// The area between a line and the split.
fn area_path(context: &CartesianDrawingContext<'_, '_>, line_path: &Path, split: f32) -> Path {
    let b = line_path.get_bounds();
    let (first, last) = if context.is_ltr() { (b.left, b.right) } else { (b.right, b.left) };
    let mut path = line_path.clone();
    path.line_to(last, split);
    path.line_to(first, split);
    path.close();
    path
}

fn fill_area(context: &mut CartesianDrawingContext<'_, '_>, area: &Path, within: Rect, paint: &Paint) {
    if within.is_empty() {
        return;
    }
    let mut canvas = context.scope.canvas();
    canvas.save();
    canvas.clip_rect_ltrb(within.left, within.top, within.right, within.bottom, ClipOp::Intersect);
    canvas.draw_path(area, paint);
    canvas.restore();
}

/// The split, within the layers' area.
fn area_split_y(
    context: &CartesianDrawingContext<'_, '_>,
    split_y: &SplitY,
    half_line_thickness: f32,
    position: Option<AxisPositionVertical>,
) -> f32 {
    let layer = context.layer_bounds;
    canvas_split_y(context, split_y, half_line_thickness, position).clamp(layer.top, layer.bottom)
}

#[derive(PartialEq)]
struct SingleAreaFill {
    fill: VicoFill,
    split_y: SplitY,
}

impl AreaFill for SingleAreaFill {
    fn draw(
        &self,
        context: &mut CartesianDrawingContext<'_, '_>,
        line_path: &Path,
        half_line_thickness: f32,
        vertical_axis_position: Option<AxisPositionVertical>,
    ) {
        let split = area_split_y(context, &self.split_y, half_line_thickness, vertical_axis_position);
        let (area, layer) = (area_path(context, line_path, split), context.layer_bounds);
        fill_area(context, &area, layer, &fill_paint(&self.fill, layer));
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// One fill between the line and `split_y` (Vico's `LineCartesianLayer.AreaFill.single`).
///
/// Kotlin: `LineCartesianLayer.AreaFill.single(fill: VicoFill, splitY: (ExtraStore) -> SeriesValue = { 0 })`
#[named]
pub fn single_area_fill(
    fill: impl Into<VicoFill>,
    #[default(|_: &ExtraStore| 0.into())] split_y: impl Fn(&ExtraStore) -> SeriesValue + 'static,
) -> Rc<dyn AreaFill> {
    Rc::new(SingleAreaFill { fill: fill.into(), split_y: split_y_lambda(split_y) })
}

#[derive(PartialEq)]
struct DoubleAreaFill {
    top_fill: VicoFill,
    bottom_fill: VicoFill,
    split_y: SplitY,
}

impl AreaFill for DoubleAreaFill {
    fn draw(
        &self,
        context: &mut CartesianDrawingContext<'_, '_>,
        line_path: &Path,
        half_line_thickness: f32,
        vertical_axis_position: Option<AxisPositionVertical>,
    ) {
        let split = area_split_y(context, &self.split_y, half_line_thickness, vertical_axis_position);
        let (area, layer) = (area_path(context, line_path, split), context.layer_bounds);
        let (top, bottom) = (Rect { bottom: split, ..layer }, Rect { top: split, ..layer });
        fill_area(context, &area, top, &fill_paint(&self.top_fill, top));
        fill_area(context, &area, bottom, &fill_paint(&self.bottom_fill, bottom));
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// `top_fill` between the line and `split_y` where the line is over it, `bottom_fill` where it is under it (Vico's
/// `LineCartesianLayer.AreaFill.double`).
///
/// Kotlin: `LineCartesianLayer.AreaFill.double(topFill: VicoFill, bottomFill: VicoFill, splitY: (ExtraStore) -> SeriesValue = { 0 })`
#[named]
pub fn double_area_fill(
    top_fill: impl Into<VicoFill>,
    bottom_fill: impl Into<VicoFill>,
    #[default(|_: &ExtraStore| 0.into())] split_y: impl Fn(&ExtraStore) -> SeriesValue + 'static,
) -> Rc<dyn AreaFill> {
    let (top_fill, bottom_fill) = (top_fill.into(), bottom_fill.into());
    Rc::new(DoubleAreaFill { top_fill, bottom_fill, split_y: split_y_lambda(split_y) })
}

#[derive(PartialEq)]
struct ColorScaleAreaFill(ColorScale);

impl AreaFill for ColorScaleAreaFill {
    fn draw(
        &self,
        context: &mut CartesianDrawingContext<'_, '_>,
        line_path: &Path,
        half_line_thickness: f32,
        vertical_axis_position: Option<AxisPositionVertical>,
    ) {
        let split = area_split_y(context, &extra_lambda(|_| 0.0), half_line_thickness, vertical_axis_position);
        let (area, layer, paint) = (area_path(context, line_path, split), context.layer_bounds, self.0.paint(context));
        fill_area(context, &area, layer, &paint);
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// The area between the line and 0, each y its color (Vico's `LineCartesianLayer.AreaFill.colorScale`).
///
/// Kotlin: `LineCartesianLayer.AreaFill.colorScale(verticalAxisPosition: AxisPositionVertical? = null, colors: ColorScaleScope.() -> Unit)`
#[named]
pub fn color_scale_area_fill(
    #[default(None)] vertical_axis_position: Option<AxisPositionVertical>,
    colors: impl Fn(&mut ColorScaleScope) + 'static,
) -> Rc<dyn AreaFill> {
    Rc::new(ColorScaleAreaFill(ColorScale::new(vertical_axis_position, colors)))
}
