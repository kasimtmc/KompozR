use super::{
    Component, DrawingContext, MeasuringContext, PositionHorizontal, PositionVertical, SameValue, Saved, VicoInsets,
    interface_eq, remember_equal,
};
use kompoz_graphics::{BlendMode, Color, Dp, LayoutDirection, Offset, Rect};
use kompoz_runtime::{KotlinProperties, kompozable, named};
use kompoz_text::{AnnotatedString, TextAlign, TextLayoutResult, TextOverflow, TextStyle};
use kompoz_ui::Constraints;
use kompoz_ui::draw::DrawScope;
use std::rc::Rc;

/// The room a text has where none is given (px; Vico's default).
pub const DefaultTextLayoutSize: i32 = 10000;

/// The least width of a [`TextComponent`] (Vico's `TextComponent.MinWidth`): [`fixed_min_width`], as wide as a text
/// ([`text_min_width`]), or an app's own.
///
/// Kotlin: `TextComponent.MinWidth`
pub trait MinWidth {
    /// The width, px.
    fn get_value(
        &self,
        context: &MeasuringContext,
        text_component: &TextComponent,
        max_width: i32,
        max_height: i32,
        rotation_degrees: f32,
    ) -> f32;
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(MinWidth);

#[derive(PartialEq)]
struct FixedMinWidth(Dp);

impl MinWidth for FixedMinWidth {
    fn get_value(&self, context: &MeasuringContext, _: &TextComponent, _: i32, _: i32, _: f32) -> f32 {
        context.px(self.0)
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

#[derive(PartialEq)]
struct TextMinWidth(AnnotatedString);

impl MinWidth for TextMinWidth {
    fn get_value(
        &self,
        context: &MeasuringContext,
        component: &TextComponent,
        max_width: i32,
        max_height: i32,
        rotation_degrees: f32,
    ) -> f32 {
        let laid = component.lay_out(context, &self.0, max_width, max_height, rotation_degrees);
        laid.layout.size.width as f32 + component.padding.px(&context.density, context.layout_direction).horizontal()
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// `value` at least (Vico's `TextComponent.MinWidth.fixed`).
///
/// Kotlin: `TextComponent.MinWidth.fixed(value: Dp = 0.dp)`
#[named]
pub fn fixed_min_width(#[default(Dp(0.0))] value: Dp) -> Rc<dyn MinWidth> {
    Rc::new(FixedMinWidth(value))
}

/// As wide as `text` at least (Vico's `TextComponent.MinWidth.text`).
///
/// Kotlin: `TextComponent.MinWidth.text(text: CharSequence)`
pub fn text_min_width(text: impl Into<AnnotatedString>) -> Rc<dyn MinWidth> {
    Rc::new(TextMinWidth(text.into()))
}

/// Text drawn beside a point (Vico's `TextComponent`): its style, lines, overflow, margins, padding and background.
#[derive(Clone, Debug, KotlinProperties)]
pub struct TextComponent {
    pub text_style: TextStyle,
    pub line_count: i32,
    pub text_overflow: TextOverflow,
    pub margins: VicoInsets,
    pub padding: VicoInsets,
    pub background: Option<Rc<dyn Component>>,
    pub min_width: Rc<dyn MinWidth>,
}

impl PartialEq for TextComponent {
    fn eq(&self, o: &Self) -> bool {
        self.text_style == o.text_style
            && self.line_count == o.line_count
            && self.text_overflow == o.text_overflow
            && self.margins == o.margins
            && self.padding == o.padding
            && self.background == o.background
            && *self.min_width == *o.min_width
    }
}

/// A text component (Vico's `TextComponent`).
#[named(type)]
pub fn TextComponent(
    #[default(TextStyle::default())] text_style: TextStyle,
    #[default(1)] line_count: i32,
    #[default(TextOverflow::Ellipsis)] text_overflow: TextOverflow,
    #[default(VicoInsets::Zero)] margins: VicoInsets,
    #[default(VicoInsets::Zero)] padding: VicoInsets,
    #[default(None)] background: Option<Rc<dyn Component>>,
    #[default(fixed_min_width())] min_width: Rc<dyn MinWidth>,
) -> TextComponent {
    TextComponent { text_style, line_count, text_overflow, margins, padding, background, min_width }
}

/// A text laid out, and the width it was given.
struct Laid {
    layout: TextLayoutResult,
    given_width: f32,
}

/// `r` turned about its middle: the box around it.
fn rotated(r: Rect, degrees: f32) -> Rect {
    if degrees % 360.0 == 0.0 {
        return r;
    }
    let (sin, cos) = degrees.to_radians().sin_cos();
    let (sin, cos) = (sin.abs(), cos.abs());
    let (w, h) = (r.width() * cos + r.height() * sin, r.width() * sin + r.height() * cos);
    let c = r.center();
    Rect { left: c.x - w / 2.0, top: c.y - h / 2.0, right: c.x + w / 2.0, bottom: c.y + h / 2.0 }
}

impl TextComponent {
    /// The text in the room there is, its margins and padding taken off (Vico's `getTextLayoutResult`): turned a
    /// quarter, the room's height is its width; at another angle, the longest line whose box fits.
    fn lay_out(
        &self,
        context: &MeasuringContext,
        text: &AnnotatedString,
        max_width: i32,
        max_height: i32,
        rotation_degrees: f32,
    ) -> Laid {
        let (density, direction) = (context.density, context.layout_direction);
        let margins = self.margins.px(&density, direction);
        let padding = self.padding.px(&density, direction);
        let width = max_width - margins.horizontal() as i32;
        let height = max_height - margins.vertical() as i32;
        let measure = |w: i32| {
            context.text_measurer.measure_with(
                text.clone(),
                self.text_style.clone(),
                self.text_overflow,
                true,
                self.line_count.max(1) as usize,
                Vec::new(),
                Constraints::new(0, w.max(0), 0, max_height.max(0)),
                direction,
                density,
                context.text_measurer.default_font_family_resolver().clone(),
                false,
            )
        };
        let along = if rotation_degrees % 180.0 == 0.0 {
            width
        } else if rotation_degrees % 90.0 == 0.0 {
            height
        } else {
            let across = measure(max_width).size.height as f32 + padding.vertical();
            let (sin, cos) = rotation_degrees.to_radians().sin_cos();
            let (sin, cos) = (sin.abs(), cos.abs());
            ((width as f32 - across * sin) / cos).min((height as f32 - across * cos) / sin) as i32
        };
        let along = (along - padding.horizontal() as i32).max(0);
        Laid { layout: measure(along), given_width: along as f32 }
    }

    /// Its text's width, or its least one where that is wider (no wider than the room).
    fn base_width(
        &self,
        context: &MeasuringContext,
        max_width: i32,
        max_height: i32,
        rotation_degrees: f32,
        laid: &Laid,
    ) -> f32 {
        let padding = self.padding.px(&context.density, context.layout_direction).horizontal();
        let min = self.min_width.get_value(context, self, max_width, max_height, rotation_degrees) - padding;
        (laid.layout.size.width as f32).max(min).min(laid.given_width)
    }

    /// Draws `text` beside `x`, `y` (px): before it, over it or after it across; above it, over it or below it.
    ///
    /// Kotlin: `draw(context: DrawingContext, text: CharSequence, x: Float, y: Float, horizontalPosition: Position.Horizontal = Position.Horizontal.Center, verticalPosition: Position.Vertical = Position.Vertical.Center, maxWidth: Int = 10000, maxHeight: Int = 10000, rotationDegrees: Float = 0f)`
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        context: &mut DrawingContext<'_, '_>,
        text: impl Into<AnnotatedString>,
        x: f32,
        y: f32,
        horizontal_position: PositionHorizontal,
        vertical_position: PositionVertical,
        max_width: i32,
        max_height: i32,
        rotation_degrees: f32,
    ) {
        let text = text.into();
        if text.text().trim().is_empty() {
            return;
        }
        let (density, direction) = (context.density, context.layout_direction);
        let ltr = direction == LayoutDirection::Ltr;
        let laid = self.lay_out(context, &text, max_width, max_height, rotation_degrees);
        let base = self.base_width(context, max_width, max_height, rotation_degrees, &laid);
        let margins = self.margins.px(&density, direction);
        let padding = self.padding.px(&density, direction);
        let (w, h) = (laid.layout.size.width as f32, laid.layout.size.height as f32);
        let (box_w, box_h) = (base + padding.horizontal(), h + padding.vertical());
        // (turned, it is placed by the box around it and drawn about its middle)
        let around = rotated(Rect { left: 0.0, top: 0.0, right: box_w, bottom: box_h }, rotation_degrees);
        let center_x = match horizontal_position {
            PositionHorizontal::Center => x,
            side if (side == PositionHorizontal::Start) == ltr => x - margins.right - around.width() / 2.0,
            _ => x + margins.left + around.width() / 2.0,
        };
        let center_y = match vertical_position {
            PositionVertical::Top => y - margins.bottom - around.height() / 2.0,
            PositionVertical::Center => y,
            PositionVertical::Bottom => y + margins.top + around.height() / 2.0,
        };
        let bounds = Rect {
            left: center_x - box_w / 2.0,
            top: center_y - box_h / 2.0,
            right: center_x + box_w / 2.0,
            bottom: center_y + box_h / 2.0,
        };
        let aligned = match self.text_style.text_align {
            TextAlign::Center => (base - w) / 2.0,
            TextAlign::Left => 0.0,
            TextAlign::Right => base - w,
            TextAlign::End => {
                if ltr {
                    base - w
                } else {
                    0.0
                }
            }
            _ => {
                if ltr {
                    0.0
                } else {
                    base - w
                }
            }
        };
        let top_left = Offset::new(bounds.left + padding.left + aligned, bounds.top + padding.top);
        let measuring = context.measuring;
        let draw = |scope: &mut DrawScope<'_>| {
            if let Some(background) = &self.background {
                let mut context = DrawingContext::new(measuring, scope);
                background.draw(&mut context, bounds.left, bounds.top, bounds.right, bounds.bottom);
            }
            // (the style's own color and alpha)
            let (color, alpha) = (Color::Unspecified, f32::NAN);
            scope.draw_text_with(&laid.layout, color, top_left, alpha, None, None, None, BlendMode::SrcOver);
        };
        if rotation_degrees % 360.0 == 0.0 {
            draw(context.scope);
        } else {
            let mut saved = Saved::new(context.scope);
            saved.canvas().rotate_about(rotation_degrees, center_x, center_y);
            draw(&mut saved);
        }
    }

    /// The box it takes (px, from 0), margins and padding in, turned by `rotation_degrees`; with `pad` as tall as its
    /// `line_count` lines (Vico's `getBounds`).
    pub(crate) fn bounds(
        &self,
        context: &MeasuringContext,
        text: &AnnotatedString,
        max_width: i32,
        max_height: i32,
        rotation_degrees: f32,
        pad: bool,
    ) -> Rect {
        let lines = text.text().matches('\n').count() as i32 + 1;
        let padded = (pad && lines < self.line_count)
            .then(|| text + &AnnotatedString::from("\n".repeat((self.line_count - lines) as usize)));
        let text = padded.as_ref().unwrap_or(text);
        let laid = self.lay_out(context, text, max_width, max_height, rotation_degrees);
        let base = self.base_width(context, max_width, max_height, rotation_degrees, &laid);
        let margins = self.margins.px(&context.density, context.layout_direction);
        let padding = self.padding.px(&context.density, context.layout_direction);
        let (w, h) = (base + padding.horizontal(), laid.layout.size.height as f32 + padding.vertical());
        let r = rotated(Rect { left: 0.0, top: 0.0, right: w, bottom: h }, rotation_degrees);
        Rect { left: 0.0, top: 0.0, right: r.width() + margins.horizontal(), bottom: r.height() + margins.vertical() }
    }

    /// The width it takes, px (Vico's `getWidth`).
    ///
    /// Kotlin: `getWidth(context: MeasuringContext, text: CharSequence, maxWidth: Int = 10000, maxHeight: Int = 10000, rotationDegrees: Float = 0f, pad: Boolean = false): Float`
    pub fn get_width(
        &self,
        context: &MeasuringContext,
        text: impl Into<AnnotatedString>,
        max_width: i32,
        max_height: i32,
        rotation_degrees: f32,
        pad: bool,
    ) -> f32 {
        self.bounds(context, &text.into(), max_width, max_height, rotation_degrees, pad).width()
    }

    /// The height it takes, px (Vico's `getHeight`).
    ///
    /// Kotlin: `getHeight(context: MeasuringContext, text: CharSequence, maxWidth: Int = 10000, maxHeight: Int = 10000, rotationDegrees: Float = 0f, pad: Boolean = false): Float`
    pub fn get_height(
        &self,
        context: &MeasuringContext,
        text: impl Into<AnnotatedString>,
        max_width: i32,
        max_height: i32,
        rotation_degrees: f32,
        pad: bool,
    ) -> f32 {
        self.bounds(context, &text.into(), max_width, max_height, rotation_degrees, pad).height()
    }
}

/// A text component remembered for its values (Vico's `rememberTextComponent`).
#[kompozable]
pub fn remember_text_component(
    #[default(TextStyle::default())] style: TextStyle,
    #[default(1)] line_count: i32,
    #[default(TextOverflow::Ellipsis)] overflow: TextOverflow,
    #[default(VicoInsets::Zero)] margins: VicoInsets,
    #[default(VicoInsets::Zero)] padding: VicoInsets,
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
