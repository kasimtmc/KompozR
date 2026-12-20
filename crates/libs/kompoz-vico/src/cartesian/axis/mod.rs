//! Axes (Vico's `cartesian.axis`): vertical ones at the start and the end, horizontal ones at the top and the bottom.

mod horizontal;
mod horizontal_placer;
mod vertical;
mod vertical_placer;

pub use horizontal::{HorizontalAxis, remember_bottom_axis, remember_top_axis};
pub use horizontal_placer::{
    HorizontalAxisItemPlacer, aligned_item_placer, extremes_item_placer, segmented_item_placer,
};
pub use vertical::{HorizontalLabelPosition, VerticalAxis, remember_end_axis, remember_start_axis};
pub use vertical_placer::{VerticalAxisItemPlacer, count_item_placer, step_item_placer};

use crate::cartesian::context::{CartesianDrawingContext, CartesianMeasuringContext};
use crate::cartesian::data::CartesianValueFormatter;
use crate::common::{
    Component, DashedShape, DefaultTextLayoutSize, ExtraLambda, LineComponent, MinWidth, PositionHorizontal,
    PositionVertical, TextComponent, VicoFill, VicoInsets, fixed_min_width, parts_eq, remember_equal, vico_theme,
};
use kompoz_graphics::{Color, Dp, Rect, RectangleShape, Shadow, Shape, UnitExt};
use kompoz_runtime::{kompozable, named};
use kompoz_text::{AnnotatedString, TextOverflow, TextStyle};
use std::rc::Rc;
use std::sync::Arc;

/// Which vertical axis (Vico's `Axis.Position.Vertical`): a layer's `vertical_axis_position` gives it that axis's
/// y-values.
///
/// Kotlin: `Axis.Position.Vertical`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AxisPositionVertical {
    Start,
    End,
}

/// Which horizontal axis (Vico's `Axis.Position.Horizontal`).
///
/// Kotlin: `Axis.Position.Horizontal`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AxisPositionHorizontal {
    Top,
    Bottom,
}

/// How wide a vertical axis is, how tall a horizontal one (Vico's `BaseAxis.Size`).
///
/// Kotlin: `BaseAxis.Size`
#[derive(Clone, PartialEq, Debug)]
pub enum BaseAxisSize {
    /// What its labels, ticks and title need, between the two ([`auto_axis_size`]).
    Auto(Dp, Dp),
    Fixed(Dp),
    /// What a label of this text needs.
    Text(AnnotatedString),
}

/// What an axis needs, between `min` and `max` (Vico's `BaseAxis.Size.Auto`).
///
/// Kotlin: `BaseAxis.Size.Auto(min: Dp = 0.dp, max: Dp = Dp.Infinity)`
#[named]
pub fn auto_axis_size(#[default(Dp(0.0))] min: Dp, #[default(Dp::Infinity)] max: Dp) -> BaseAxisSize {
    BaseAxisSize::Auto(min, max)
}

/// As large as `value` (Vico's `BaseAxis.Size.Fixed`).
///
/// Kotlin: `BaseAxis.Size.Fixed(value: Dp)`
#[named]
pub fn fixed_axis_size(value: Dp) -> BaseAxisSize {
    BaseAxisSize::Fixed(value)
}

/// As large as a label of `text` needs (Vico's `BaseAxis.Size.Text`).
///
/// Kotlin: `BaseAxis.Size.Text(text: CharSequence)`
#[named]
pub fn text_axis_size(text: impl Into<AnnotatedString>) -> BaseAxisSize {
    BaseAxisSize::Text(text.into())
}

/// Where an axis's ticks are beside its line (Vico's `BaseAxis.TickPosition`).
///
/// Kotlin: `BaseAxis.TickPosition`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TickPosition {
    Outside,
    Inside,
    Cross,
}

/// Whether an axis's line and ticks are under the layers or over them (Vico's `BaseAxis.LineDrawingOrder`).
///
/// Kotlin: `BaseAxis.LineDrawingOrder`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LineDrawingOrder {
    UnderLayers,
    OverLayers,
}

/// Where an axis's title is (Vico's `BaseAxis.TitlePosition`): along it, or at its end.
///
/// Kotlin: `BaseAxis.TitlePosition`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TitlePosition {
    Side,
    End,
}

// ---- What both kinds have --------------------------------------------------------------------------------------------

/// What both kinds of axis are made of (Vico's `BaseAxis`).
#[derive(Clone, Debug)]
pub(crate) struct AxisParts {
    pub line: Option<LineComponent>,
    pub label: Option<TextComponent>,
    pub label_rotation_degrees: f32,
    pub value_formatter: Rc<dyn CartesianValueFormatter>,
    pub tick: Option<LineComponent>,
    pub tick_length: Dp,
    pub guideline: Option<LineComponent>,
    pub size: BaseAxisSize,
    pub title_component: Option<TextComponent>,
    pub title: ExtraLambda<Option<AnnotatedString>>,
    pub tick_position: TickPosition,
    pub line_drawing_order: LineDrawingOrder,
    pub title_position: TitlePosition,
}

parts_eq!(AxisParts {
    line, label, label_rotation_degrees, tick, tick_length, guideline, size, title_component, title, tick_position,
    line_drawing_order, title_position;
    value_formatter
});

/// Where an axis is in a chart laid out, and what was measured of it.
#[derive(Clone, Debug, Default)]
pub(crate) struct AxisFrame {
    pub bounds: Rect,
    /// The other axes' bounds: what would be over them isn't drawn.
    pub restricted: Vec<Rect>,
    /// The room a label has across; a vertical axis's inside ones have none of their own.
    pub max_label_width: Option<f32>,
    pub max_label_height: f32,
    /// The room its title takes beside its labels.
    pub title_size: f32,
}

impl AxisFrame {
    fn is_free(&self, r: Rect) -> bool {
        !self.restricted.iter().any(|b| b.overlaps(r))
    }
}

impl AxisParts {
    fn line_thickness(&self, context: &CartesianMeasuringContext) -> f32 {
        self.line.as_ref().map_or(0.0, |l| context.px(l.thickness))
    }
    fn tick_thickness(&self, context: &CartesianMeasuringContext) -> f32 {
        self.tick.as_ref().map_or(0.0, |l| context.px(l.thickness))
    }
    fn guideline_thickness(&self, context: &CartesianMeasuringContext) -> f32 {
        self.guideline.as_ref().map_or(0.0, |l| context.px(l.thickness))
    }
    fn tick_length(&self, context: &CartesianMeasuringContext) -> f32 {
        if self.tick.is_some() { context.px(self.tick_length) } else { 0.0 }
    }

    /// How far the ticks reach out of the line.
    fn outward_tick_length(&self, context: &CartesianMeasuringContext) -> f32 {
        match self.tick_position {
            TickPosition::Outside => self.tick_length(context),
            TickPosition::Inside => 0.0,
            TickPosition::Cross => self.tick_length(context) / 2.0,
        }
    }

    /// Its title and what draws it, where it has both.
    fn title(&self, context: &CartesianMeasuringContext) -> Option<(AnnotatedString, &TextComponent)> {
        let component = self.title_component.as_ref()?;
        (self.title.f)(&context.extra_store).map(|t| (t, component))
    }

    /// What a label takes, as large as it likes.
    fn label_bounds(&self, context: &CartesianMeasuringContext, text: &AnnotatedString, pad: bool) -> Rect {
        let Some(label) = &self.label else { return Rect::default() };
        let any = DefaultTextLayoutSize;
        label.bounds(context, text, any, any, self.label_rotation_degrees, pad)
    }
}

/// Draws `text` where none of the other axes is.
#[allow(clippy::too_many_arguments)]
fn draw_title(
    context: &mut CartesianDrawingContext<'_, '_>,
    frame: &AxisFrame,
    component: &TextComponent,
    text: AnnotatedString,
    (x, y): (f32, f32),
    horizontal: PositionHorizontal,
    vertical: PositionVertical,
    (max_width, max_height): (f32, f32),
    rotation_degrees: f32,
) {
    let (max_width, max_height) = (max_width.max(1.0) as i32, max_height.max(1.0) as i32);
    let size = component.bounds(context, &text, max_width, max_height, rotation_degrees, false);
    if frame.is_free(beside(size, x, y, horizontal, vertical, context.is_ltr())) {
        let mut drawing = context.drawing();
        component.draw(&mut drawing, text, x, y, horizontal, vertical, max_width, max_height, rotation_degrees);
    }
}

/// A box (from 0) beside a point, as a text is drawn there.
fn beside(size: Rect, x: f32, y: f32, horizontal: PositionHorizontal, vertical: PositionVertical, ltr: bool) -> Rect {
    let left = match horizontal {
        PositionHorizontal::Center => x - size.width() / 2.0,
        side if (side == PositionHorizontal::Start) == ltr => x - size.width(),
        _ => x,
    };
    let top = match vertical {
        PositionVertical::Top => y - size.height(),
        PositionVertical::Center => y - size.height() / 2.0,
        PositionVertical::Bottom => y,
    };
    size.translate_by(left, top)
}

// ---- The axes' components --------------------------------------------------------------------------------------------

/// 12 sp.
fn label_style(color: Color) -> TextStyle {
    TextStyle { color, font_size: 12.sp(), ..TextStyle::default() }
}

/// An axis's labels (Vico's `rememberAxisLabelComponent`): by default 12 sp in the theme's text color.
#[kompozable]
pub fn remember_axis_label_component(
    #[default(label_style(vico_theme().text_color))] style: TextStyle,
    #[default(1)] line_count: i32,
    #[default(TextOverflow::Ellipsis)] overflow: TextOverflow,
    #[default(VicoInsets::Zero)] margins: VicoInsets,
    #[default(VicoInsets::all(Dp(4.0)))] padding: VicoInsets,
    #[default(None)] background: Option<Rc<dyn Component>>,
    #[default(fixed_min_width())] min_width: Rc<dyn MinWidth>,
) -> TextComponent {
    remember_equal(TextComponent {
        text_style: style,
        line_count,
        text_overflow: overflow,
        margins,
        padding,
        background,
        min_width,
    })
}

/// An axis's line (Vico's `rememberAxisLineComponent`): by default 1 dp in the theme's line color.
#[kompozable]
pub fn remember_axis_line_component(
    #[default(VicoFill::from(vico_theme().line_color))] fill: VicoFill,
    #[default(Dp(1.0))] thickness: Dp,
    #[default(Arc::new(RectangleShape))] shape: Arc<dyn Shape>,
    #[default(VicoInsets::Zero)] margins: VicoInsets,
    #[default(VicoFill::Transparent)] stroke_fill: VicoFill,
    #[default(Dp(0.0))] stroke_thickness: Dp,
    #[default(Vec::new())] shadows: Vec<Shadow>,
) -> LineComponent {
    remember_equal(LineComponent { fill, thickness, shape, margins, stroke_fill, stroke_thickness, shadows })
}

/// An axis's ticks (Vico's `rememberAxisTickComponent`): by default 1 dp in the theme's line color.
#[kompozable]
pub fn remember_axis_tick_component(
    #[default(VicoFill::from(vico_theme().line_color))] fill: VicoFill,
    #[default(Dp(1.0))] thickness: Dp,
    #[default(Arc::new(RectangleShape))] shape: Arc<dyn Shape>,
    #[default(VicoInsets::Zero)] margins: VicoInsets,
    #[default(VicoFill::Transparent)] stroke_fill: VicoFill,
    #[default(Dp(0.0))] stroke_thickness: Dp,
    #[default(Vec::new())] shadows: Vec<Shadow>,
) -> LineComponent {
    remember_equal(LineComponent { fill, thickness, shape, margins, stroke_fill, stroke_thickness, shadows })
}

/// An axis's guidelines (Vico's `rememberAxisGuidelineComponent`): by default 1 dp in the theme's line color, dashed.
#[kompozable]
pub fn remember_axis_guideline_component(
    #[default(VicoFill::from(vico_theme().line_color))] fill: VicoFill,
    #[default(Dp(1.0))] thickness: Dp,
    #[default(Arc::new(DashedShape()))] shape: Arc<dyn Shape>,
    #[default(VicoInsets::Zero)] margins: VicoInsets,
    #[default(VicoFill::Transparent)] stroke_fill: VicoFill,
    #[default(Dp(0.0))] stroke_thickness: Dp,
    #[default(Vec::new())] shadows: Vec<Shadow>,
) -> LineComponent {
    remember_equal(LineComponent { fill, thickness, shape, margins, stroke_fill, stroke_thickness, shadows })
}
