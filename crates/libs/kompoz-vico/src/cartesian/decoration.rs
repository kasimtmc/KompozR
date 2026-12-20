//! Decorations (Vico's `cartesian.decoration`): what is drawn over (or under) the layers besides the data — a line
//! at a y, a box between two.

use crate::cartesian::axis::AxisPositionVertical;
use crate::cartesian::context::CartesianDrawingContext;
use crate::common::{
    Component, DecimalFormat, DefaultTextLayoutSize, ExtraStore, Lambda, LineComponent, PositionHorizontal,
    PositionVertical, SameValue, ShapeComponent, TextComponent, extra_lambda, format_value, interface_eq, parts_eq,
};
use kompoz_runtime::named;
use kompoz_text::AnnotatedString;
use std::ops::RangeInclusive;
use std::rc::Rc;

/// Something a chart draws besides its data (Vico's `Decoration`): [`HorizontalLine`], [`HorizontalBox`], or an
/// app's own. Its parts are drawn under the layers and over them.
pub trait Decoration {
    /// Draws what goes under the layers (nothing by default).
    fn draw_under_layers(&self, context: &mut CartesianDrawingContext<'_, '_>) {
        let _ = context;
    }
    /// Draws what goes over the layers (nothing by default).
    fn draw_over_layers(&self, context: &mut CartesianDrawingContext<'_, '_>) {
        let _ = context;
    }
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(Decoration);

/// A value as Vico's `format()` writes it: two decimals at most.
fn plain(value: f64) -> String {
    let format = DecimalFormat {
        decimal_count: 2,
        decimal_separator: ".".into(),
        thousands_separator: String::new(),
        prefix: String::new(),
        suffix: String::new(),
    };
    format_value(value, &format)
}

/// What marks a default label: one is equal to another (its y is compared besides).
struct DefaultLabel;

/// Where a label goes across the layers' area.
fn label_x(context: &CartesianDrawingContext<'_, '_>, position: PositionHorizontal) -> f32 {
    let layer = context.layer_bounds;
    let (start, end) = if context.is_ltr() { (layer.left, layer.right) } else { (layer.right, layer.left) };
    match position {
        PositionHorizontal::Start => start,
        PositionHorizontal::Center => layer.center().x,
        PositionHorizontal::End => end,
    }
}

/// The other side (Vico's `-position`): a label at the start goes after it.
fn opposite(position: PositionHorizontal) -> PositionHorizontal {
    match position {
        PositionHorizontal::Start => PositionHorizontal::End,
        PositionHorizontal::Center => PositionHorizontal::Center,
        PositionHorizontal::End => PositionHorizontal::Start,
    }
}

fn canvas_y(context: &CartesianDrawingContext<'_, '_>, y: f64, position: Option<AxisPositionVertical>) -> f32 {
    let (layer, range) = (context.layer_bounds, context.ranges.get_y_range(position));
    layer.bottom - range.fraction(y) * layer.height()
}

/// A line across the layers at a y, with a label (Vico's `HorizontalLine`): over the layers.
pub struct HorizontalLine {
    y: Lambda<dyn Fn(&ExtraStore) -> f64>,
    line: LineComponent,
    label_component: Option<TextComponent>,
    label: Lambda<dyn Fn(&ExtraStore) -> AnnotatedString>,
    horizontal_label_position: PositionHorizontal,
    vertical_label_position: PositionVertical,
    label_rotation_degrees: f32,
    vertical_axis_position: Option<AxisPositionVertical>,
}

parts_eq!(HorizontalLine {
    y, line, label_component, label, horizontal_label_position, vertical_label_position, label_rotation_degrees,
    vertical_axis_position;
});

/// A line at the y `y` gives (read with the data's extras), drawn with `line`; `label_component` draws `label`
/// (the y by default) at its start, above it.
///
/// Kotlin: `HorizontalLine(y: (ExtraStore) -> Double, line: LineComponent, labelComponent: TextComponent? = null, label: (ExtraStore) -> CharSequence = { y(it).format() }, horizontalLabelPosition: Position.Horizontal = Position.Horizontal.Start, verticalLabelPosition: Position.Vertical = Position.Vertical.Top, labelRotationDegrees: Float = 0f, verticalAxisPosition: Axis.Position.Vertical? = null)`
#[named(type)]
#[allow(clippy::too_many_arguments)]
pub fn HorizontalLine(
    y: impl Fn(&ExtraStore) -> f64 + 'static,
    line: LineComponent,
    #[default(None)] label_component: Option<TextComponent>,
    #[default(None)] label: Option<Rc<dyn Fn(&ExtraStore) -> AnnotatedString>>,
    #[default(PositionHorizontal::Start)] horizontal_label_position: PositionHorizontal,
    #[default(PositionVertical::Top)] vertical_label_position: PositionVertical,
    #[default(0.0)] label_rotation_degrees: f32,
    #[default(None)] vertical_axis_position: Option<AxisPositionVertical>,
) -> HorizontalLine {
    let y = extra_lambda(y);
    let label = match label {
        Some(label) => Lambda::new::<Rc<dyn Fn(&ExtraStore) -> AnnotatedString>>(label, None),
        None => {
            let of = y.f.clone();
            let text: Rc<dyn Fn(&ExtraStore) -> AnnotatedString> =
                Rc::new(move |extras: &ExtraStore| AnnotatedString::from(plain(of(extras))));
            Lambda::new::<DefaultLabel>(text, None)
        }
    };
    HorizontalLine {
        y,
        line,
        label_component,
        label,
        horizontal_label_position,
        vertical_label_position,
        label_rotation_degrees,
        vertical_axis_position,
    }
}

impl Decoration for HorizontalLine {
    fn draw_over_layers(&self, context: &mut CartesianDrawingContext<'_, '_>) {
        let extras = context.extra_store.clone();
        let y = canvas_y(context, (self.y.f)(&extras), self.vertical_axis_position);
        let layer = context.layer_bounds;
        self.line.draw_horizontal(&mut context.drawing(), layer.left, layer.right, y, 1.0);
        let Some(component) = &self.label_component else { return };
        let label = (self.label.f)(&extras);
        let rotation = self.label_rotation_degrees;
        let height = component.bounds(context, &label, DefaultTextLayoutSize, DefaultTextLayoutSize, rotation, false);
        let half = context.px(self.line.thickness) / 2.0;
        let vertical = self.vertical_label_position.in_bounds(layer, height.height(), y, half);
        let label_y = match vertical {
            PositionVertical::Top => y - half,
            PositionVertical::Center => y,
            PositionVertical::Bottom => y + half,
        };
        let x = label_x(context, self.horizontal_label_position);
        let horizontal = opposite(self.horizontal_label_position);
        let max_width = layer.width() as i32;
        component.draw(
            &mut context.drawing(),
            label,
            x,
            label_y,
            horizontal,
            vertical,
            max_width,
            DefaultTextLayoutSize,
            rotation,
        );
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// A box across the layers between two y-values, with a label (Vico's `HorizontalBox`): over the layers.
pub struct HorizontalBox {
    y: Lambda<dyn Fn(&ExtraStore) -> RangeInclusive<f64>>,
    r#box: ShapeComponent,
    label_component: Option<TextComponent>,
    label: Lambda<dyn Fn(&ExtraStore) -> AnnotatedString>,
    horizontal_label_position: PositionHorizontal,
    vertical_label_position: PositionVertical,
    label_rotation_degrees: f32,
    vertical_axis_position: Option<AxisPositionVertical>,
}

parts_eq!(HorizontalBox {
    y, r#box, label_component, label, horizontal_label_position, vertical_label_position, label_rotation_degrees,
    vertical_axis_position;
});

/// A box between the y-values `y` gives, drawn with `box`; `label_component` draws `label` ("a–b" by default) at
/// its start, at its top.
///
/// Kotlin: `HorizontalBox(y: (ExtraStore) -> ClosedFloatingPointRange<Double>, box: ShapeComponent, labelComponent: TextComponent? = null, label: (ExtraStore) -> CharSequence = { "a–b" }, horizontalLabelPosition: Position.Horizontal = Position.Horizontal.Start, verticalLabelPosition: Position.Vertical = Position.Vertical.Top, labelRotationDegrees: Float = 0f, verticalAxisPosition: Axis.Position.Vertical? = null)`
#[named(type)]
#[allow(clippy::too_many_arguments)]
pub fn HorizontalBox(
    y: impl Fn(&ExtraStore) -> RangeInclusive<f64> + 'static,
    r#box: ShapeComponent,
    #[default(None)] label_component: Option<TextComponent>,
    #[default(None)] label: Option<Rc<dyn Fn(&ExtraStore) -> AnnotatedString>>,
    #[default(PositionHorizontal::Start)] horizontal_label_position: PositionHorizontal,
    #[default(PositionVertical::Top)] vertical_label_position: PositionVertical,
    #[default(0.0)] label_rotation_degrees: f32,
    #[default(None)] vertical_axis_position: Option<AxisPositionVertical>,
) -> HorizontalBox {
    let y = extra_lambda(y);
    let label = match label {
        Some(label) => Lambda::new::<Rc<dyn Fn(&ExtraStore) -> AnnotatedString>>(label, None),
        None => {
            let of = y.f.clone();
            let text: Rc<dyn Fn(&ExtraStore) -> AnnotatedString> = Rc::new(move |extras: &ExtraStore| {
                let y = of(extras);
                AnnotatedString::from(format!("{}–{}", plain(*y.start()), plain(*y.end())))
            });
            Lambda::new::<DefaultLabel>(text, None)
        }
    };
    HorizontalBox {
        y,
        r#box,
        label_component,
        label,
        horizontal_label_position,
        vertical_label_position,
        label_rotation_degrees,
        vertical_axis_position,
    }
}

impl Decoration for HorizontalBox {
    fn draw_over_layers(&self, context: &mut CartesianDrawingContext<'_, '_>) {
        let extras = context.extra_store.clone();
        let y = (self.y.f)(&extras);
        let top = canvas_y(context, *y.end(), self.vertical_axis_position);
        let bottom = canvas_y(context, *y.start(), self.vertical_axis_position);
        let layer = context.layer_bounds;
        self.r#box.draw(&mut context.drawing(), layer.left, top, layer.right, bottom);
        let Some(component) = &self.label_component else { return };
        let label = (self.label.f)(&extras);
        let label_y = match self.vertical_label_position {
            PositionVertical::Top => top,
            PositionVertical::Center => (top + bottom) / 2.0,
            PositionVertical::Bottom => bottom,
        };
        let rotation = self.label_rotation_degrees;
        let height = component.bounds(context, &label, DefaultTextLayoutSize, DefaultTextLayoutSize, rotation, false);
        let vertical = self.vertical_label_position.in_bounds(layer, height.height(), label_y, 0.0);
        let x = label_x(context, self.horizontal_label_position);
        let horizontal = opposite(self.horizontal_label_position);
        let max_width = layer.width() as i32;
        component.draw(
            &mut context.drawing(),
            label,
            x,
            label_y,
            horizontal,
            vertical,
            max_width,
            DefaultTextLayoutSize,
            rotation,
        );
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}
