use super::{DrawingContext, SameValue, VicoFill, VicoInsets, interface_eq, remember_equal};
use kompoz_graphics::{Dp, Matrix, Offset, Outline, Path, Rect, RectangleShape, Shadow, Shape, Size};
use kompoz_runtime::{KotlinProperties, kompozable, named};
use kompoz_ui::draw::{Paint, PaintingStyle};
use std::sync::Arc;

/// Something drawn in a rect (Vico's `Component`): a [`ShapeComponent`], a [`LineComponent`], or an app's own.
pub trait Component {
    /// Draws it from `left`, `top` to `right`, `bottom` (px on the chart's canvas).
    fn draw(&self, context: &mut DrawingContext<'_, '_>, left: f32, top: f32, right: f32, bottom: f32);
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(Component);

/// The paint of a fill over `area`: a brush made for its size, from its top left.
pub(crate) fn fill_paint(fill: &VicoFill, area: Rect) -> Paint {
    match &fill.brush {
        None => Paint { color: fill.color, ..Paint::default() },
        Some(brush) => {
            let mut at = Matrix::IDENTITY;
            at.translate(area.left, area.top, 0.0);
            let size = Size::new(area.width().max(0.0), area.height().max(0.0));
            Paint { shader: Some(brush.create_shader(size).transformed(&at)), ..Paint::default() }
        }
    }
}

/// A shape filled (and stroked) within margins, over its shadows (Vico's `ShapeComponent`).
#[derive(Clone, Debug, KotlinProperties)]
pub struct ShapeComponent {
    pub fill: VicoFill,
    pub shape: Arc<dyn Shape>,
    pub margins: VicoInsets,
    pub stroke_fill: VicoFill,
    pub stroke_thickness: Dp,
    pub shadows: Vec<Shadow>,
}

impl PartialEq for ShapeComponent {
    fn eq(&self, o: &Self) -> bool {
        self.fill == o.fill
            && *self.shape == *o.shape
            && self.margins == o.margins
            && self.stroke_fill == o.stroke_fill
            && self.stroke_thickness == o.stroke_thickness
            && self.shadows == o.shadows
    }
}

/// A shape component (Vico's `ShapeComponent`).
#[named(type)]
pub fn ShapeComponent(
    #[default(VicoFill::Black)] fill: VicoFill,
    #[default(Arc::new(RectangleShape))] shape: Arc<dyn Shape>,
    #[default(VicoInsets::Zero)] margins: VicoInsets,
    #[default(VicoFill::Transparent)] stroke_fill: VicoFill,
    #[default(Dp(0.0))] stroke_thickness: Dp,
    #[default(Vec::new())] shadows: Vec<Shadow>,
) -> ShapeComponent {
    ShapeComponent { fill, shape, margins, stroke_fill, stroke_thickness, shadows }
}

#[named]
impl ShapeComponent {
    /// This with those given in place of its own (Vico's `copy`).
    pub fn copy(
        &self,
        #[default(self.fill.clone())] fill: VicoFill,
        #[default(self.shape.clone())] shape: Arc<dyn Shape>,
        #[default(self.margins)] margins: VicoInsets,
        #[default(self.stroke_fill.clone())] stroke_fill: VicoFill,
        #[default(self.stroke_thickness)] stroke_thickness: Dp,
        #[default(self.shadows.clone())] shadows: Vec<Shadow>,
    ) -> ShapeComponent {
        ShapeComponent { fill, shape, margins, stroke_fill, stroke_thickness, shadows }
    }
}

impl Component for ShapeComponent {
    fn draw(&self, context: &mut DrawingContext<'_, '_>, left: f32, top: f32, right: f32, bottom: f32) {
        let (density, direction) = (context.density, context.layout_direction);
        let margins = self.margins.px(&density, direction);
        let mut r = Rect {
            left: left + margins.left,
            top: top + margins.top,
            right: right - margins.right,
            bottom: bottom - margins.bottom,
        };
        if r.is_empty() {
            return;
        }
        // (the stroke within the rect: its middle half its thickness in)
        let stroke = density.to_px(self.stroke_thickness).max(0.0);
        if stroke != 0.0 {
            let half = stroke / 2.0;
            r = Rect { left: r.left + half, top: r.top + half, right: r.right - half, bottom: r.bottom - half };
            if r.left > r.right || r.top > r.bottom {
                return;
            }
        }
        let origin = context.scope.origin();
        for shadow in &self.shadows {
            let at = r.translate_by(origin.x, origin.y);
            context.scope.context().draw_shape_shadow(at, &*self.shape, direction, &density, shadow, false);
        }
        let outline = moved(self.shape.create_outline(r.size(), direction, &density), r.top_left());
        if !self.fill.is_transparent() {
            draw_outline(context, &outline, &fill_paint(&self.fill, r));
        }
        if stroke != 0.0 && !self.stroke_fill.is_transparent() {
            let paint =
                Paint { style: PaintingStyle::Stroke, stroke_width: stroke, ..fill_paint(&self.stroke_fill, r) };
            draw_outline(context, &outline, &paint);
        }
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// An outline made at the origin, at `by` (no canvas moved for it).
fn moved(outline: Outline, by: Offset) -> Outline {
    match outline {
        Outline::Rectangle(r) => Outline::Rectangle(r.translate_by(by.x, by.y)),
        other => {
            let (mut at_origin, mut path) = (Path::new(), Path::new());
            at_origin.add_outline(&other);
            path.add_path(&at_origin, by);
            Outline::Generic(path)
        }
    }
}

fn draw_outline(context: &mut DrawingContext<'_, '_>, outline: &Outline, paint: &Paint) {
    let mut canvas = context.scope.canvas();
    match outline {
        Outline::Rectangle(r) => canvas.draw_rect(*r, paint),
        Outline::Generic(p) => canvas.draw_path(p, paint),
        Outline::Rounded(_) => unreachable!("moved as a path"),
    }
}

/// A shape component remembered for its values (Vico's `rememberShapeComponent`).
#[kompozable]
pub fn remember_shape_component(
    #[default(VicoFill::Black)] fill: VicoFill,
    #[default(Arc::new(RectangleShape))] shape: Arc<dyn Shape>,
    #[default(VicoInsets::Zero)] margins: VicoInsets,
    #[default(VicoFill::Transparent)] stroke_fill: VicoFill,
    #[default(Dp(0.0))] stroke_thickness: Dp,
    #[default(Vec::new())] shadows: Vec<Shadow>,
) -> ShapeComponent {
    remember_equal(ShapeComponent { fill, shape, margins, stroke_fill, stroke_thickness, shadows })
}

/// A [`ShapeComponent`] drawn as a line `thickness` thick (Vico's `LineComponent`): an axis's line, a column.
#[derive(Clone, Debug, KotlinProperties)]
pub struct LineComponent {
    pub fill: VicoFill,
    pub thickness: Dp,
    pub shape: Arc<dyn Shape>,
    pub margins: VicoInsets,
    pub stroke_fill: VicoFill,
    pub stroke_thickness: Dp,
    pub shadows: Vec<Shadow>,
}

impl PartialEq for LineComponent {
    fn eq(&self, o: &Self) -> bool {
        self.thickness == o.thickness && self.as_shape() == o.as_shape()
    }
}

/// A line component (Vico's `LineComponent`).
#[named(type)]
pub fn LineComponent(
    fill: VicoFill,
    #[default(Dp(1.0))] thickness: Dp,
    #[default(Arc::new(RectangleShape))] shape: Arc<dyn Shape>,
    #[default(VicoInsets::Zero)] margins: VicoInsets,
    #[default(VicoFill::Transparent)] stroke_fill: VicoFill,
    #[default(Dp(0.0))] stroke_thickness: Dp,
    #[default(Vec::new())] shadows: Vec<Shadow>,
) -> LineComponent {
    LineComponent { fill, thickness, shape, margins, stroke_fill, stroke_thickness, shadows }
}

#[named]
impl LineComponent {
    /// This with those given in place of its own (Vico's `copy`).
    #[allow(clippy::too_many_arguments)]
    pub fn copy(
        &self,
        #[default(self.fill.clone())] fill: VicoFill,
        #[default(self.thickness)] thickness: Dp,
        #[default(self.shape.clone())] shape: Arc<dyn Shape>,
        #[default(self.margins)] margins: VicoInsets,
        #[default(self.stroke_fill.clone())] stroke_fill: VicoFill,
        #[default(self.stroke_thickness)] stroke_thickness: Dp,
        #[default(self.shadows.clone())] shadows: Vec<Shadow>,
    ) -> LineComponent {
        LineComponent { fill, thickness, shape, margins, stroke_fill, stroke_thickness, shadows }
    }
}

impl LineComponent {
    fn as_shape(&self) -> ShapeComponent {
        ShapeComponent {
            fill: self.fill.clone(),
            shape: self.shape.clone(),
            margins: self.margins,
            stroke_fill: self.stroke_fill.clone(),
            stroke_thickness: self.stroke_thickness,
            shadows: self.shadows.clone(),
        }
    }

    /// Draws it from `left` to `right`, its middle at `y` (Vico's `drawHorizontal`).
    ///
    /// Kotlin: `drawHorizontal(context: DrawingContext, left: Float, right: Float, y: Float, thicknessFactor: Float = 1f)`
    pub fn draw_horizontal(
        &self,
        context: &mut DrawingContext<'_, '_>,
        left: f32,
        right: f32,
        y: f32,
        thickness_factor: f32,
    ) {
        let half = thickness_factor * context.px(self.thickness) / 2.0;
        self.draw(context, left, y - half, right, y + half);
    }

    /// Draws it from `top` to `bottom`, its middle at `x` (Vico's `drawVertical`).
    ///
    /// Kotlin: `drawVertical(context: DrawingContext, x: Float, top: Float, bottom: Float, thicknessFactor: Float = 1f)`
    pub fn draw_vertical(
        &self,
        context: &mut DrawingContext<'_, '_>,
        x: f32,
        top: f32,
        bottom: f32,
        thickness_factor: f32,
    ) {
        let half = thickness_factor * context.px(self.thickness) / 2.0;
        self.draw(context, x - half, top, x + half, bottom);
    }
}

impl Component for LineComponent {
    fn draw(&self, context: &mut DrawingContext<'_, '_>, left: f32, top: f32, right: f32, bottom: f32) {
        self.as_shape().draw(context, left, top, right, bottom);
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// A line component remembered for its values (Vico's `rememberLineComponent`).
#[kompozable]
pub fn remember_line_component(
    #[default(VicoFill::Black)] fill: VicoFill,
    #[default(Dp(1.0))] thickness: Dp,
    #[default(Arc::new(RectangleShape))] shape: Arc<dyn Shape>,
    #[default(VicoInsets::Zero)] margins: VicoInsets,
    #[default(VicoFill::Transparent)] stroke_fill: VicoFill,
    #[default(Dp(0.0))] stroke_thickness: Dp,
    #[default(Vec::new())] shadows: Vec<Shadow>,
) -> LineComponent {
    remember_equal(LineComponent { fill, thickness, shape, margins, stroke_fill, stroke_thickness, shadows })
}
