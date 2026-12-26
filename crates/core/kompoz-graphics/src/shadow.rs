//! A shadow (Compose's `androidx.compose.ui.graphics.Shadow`): what text casts, and what dropShadow and
//! innerShadow draw.

use crate::brush::{BlendMode, Brush, lerp_brush_nullable};
use crate::color::{Color, lerp_color};
use crate::geometry::{Offset, lerp, lerp_offset};
use crate::unit::{Density, Dp, DpOffset, lerp_dp};

/// A shadow (Compose's Shadow, for text and, with spread, for dropShadow/innerShadow): its color, how far it is
/// moved and how much it is blurred (px), and how much bigger (a drop shadow) or smaller (an inner one's hole) the
/// shape is.
#[derive(Clone, PartialEq, Debug)]
pub struct Shadow {
    pub color: Color,
    pub offset: Offset,
    pub blur_radius: f32,
    /// Not for text.
    pub spread: f32,
    /// Not for text either (Compose 1.9's dropShadow and innerShadow): a brush painting it instead of the color
    /// (spread over what it covers).
    pub brush: Option<Brush>,
    /// Its alpha.
    pub alpha: f32,
    /// How it goes onto what is under it.
    pub blend_mode: BlendMode,
}

impl Shadow {
    /// Black, where it is, sharp (Compose's Shadow.None: no shadow drawn, as nothing is moved or blurred).
    pub const None: Shadow = Shadow {
        color: DefaultShadowColor,
        offset: Offset::Zero,
        blur_radius: 0.0,
        spread: 0.0,
        brush: None,
        alpha: 1.0,
        blend_mode: BlendMode::SrcOver,
    };

    /// One of `color`, moved, blurred and spread, painted by no brush, opaque, over what is under it.
    pub fn new(color: Color, offset: Offset, blur_radius: f32, spread: f32) -> Shadow {
        Shadow { color, offset, blur_radius, spread, ..Shadow::default() }
    }
}

/// Black, where it is, sharp.
impl Default for Shadow {
    fn default() -> Shadow {
        Shadow::None
    }
}

/// Compose's default shadow color.
pub const DefaultShadowColor: Color = Color::Black;

/// A text's shadow: of `color`, moved by `offset`, blurred by `blur_radius` (px).
///
/// Kotlin: `Shadow(color: Color = Color(0xFF000000), offset: Offset = Offset.Zero, blurRadius: Float = 0.0f)`
#[kompoz_runtime::named(type)]
pub fn Shadow(
    #[default(DefaultShadowColor)] color: Color,
    #[default(Offset::Zero)] offset: Offset,
    #[default(0.0)] blur_radius: f32,
) -> Shadow {
    Shadow::new(color, offset, blur_radius, 0.0)
}

/// Between two shadows (Compose's lerp(Shadow, Shadow, fraction)): the color, offset, blur, spread and alpha
/// along, the brush and blend mode the nearer one's.
pub fn lerp_shadow(start: &Shadow, stop: &Shadow, fraction: f32) -> Shadow {
    let near = if fraction < 0.5 { start } else { stop };
    Shadow {
        color: lerp_color(start.color, stop.color, fraction),
        offset: lerp_offset(start.offset, stop.offset, fraction),
        blur_radius: lerp(start.blur_radius, stop.blur_radius, fraction),
        spread: lerp(start.spread, stop.spread, fraction),
        brush: near.brush.clone(),
        alpha: lerp(start.alpha, stop.alpha, fraction),
        blend_mode: near.blend_mode,
    }
}

// ---- the shadows of shapes --------------------------------------------------------------------------------------

/// How a drop shadow or an inner shadow of a shape is drawn (Compose's `androidx.compose.ui.graphics.shadow.Shadow`,
/// what `Modifier.dropShadow`, `Modifier.innerShadow` and a style's `dropShadow`/`innerShadow` take): its blur radius,
/// how much the shape grows (a drop shadow) or its hole shrinks (an inner one) and how far it is moved, in dp; its
/// color, or a brush painting it instead (a solid one taken as its color), its alpha (within 0..=1) and blend mode.
/// Kotlin's other `Shadow`, text's, is [`Shadow`] (px): this one is in dp, turned to px where it is drawn.
///
/// Kotlin's `Shadow` as a written type is text's: leave the type of a shape's shadow out (`val s = Shadow(radius =
/// …)`), as Kotlin infers it.
#[derive(Clone, PartialEq, Debug)]
pub struct ShapeShadow {
    pub radius: Dp,
    pub spread: Dp,
    pub offset: DpOffset,
    pub color: Color,
    pub brush: Option<Brush>,
    pub alpha: f32,
    pub blend_mode: BlendMode,
}

impl ShapeShadow {
    /// Every field given, as Compose's internal constructor takes them: a solid brush its color, the alpha within
    /// 0..=1.
    pub fn new(
        radius: Dp,
        spread: Dp,
        offset: DpOffset,
        color: Color,
        brush: Option<Brush>,
        alpha: f32,
        blend_mode: BlendMode,
    ) -> ShapeShadow {
        let (color, brush) = match brush.as_ref().and_then(Brush::solid_color) {
            Some(c) => (c, None),
            None => (color, brush),
        };
        ShapeShadow { radius, spread, offset, color, brush, alpha: alpha.clamp(0.0, 1.0), blend_mode }
    }

    /// The shadow in px at `density`, as it is drawn.
    pub fn to_px(&self, density: &Density) -> Shadow {
        Shadow {
            color: self.color,
            offset: Offset::new(density.to_px(self.offset.x), density.to_px(self.offset.y)),
            blur_radius: density.to_px(self.radius),
            spread: density.to_px(self.spread),
            brush: self.brush.clone(),
            alpha: self.alpha,
            blend_mode: self.blend_mode,
        }
    }

    /// The same, transparent and without its brush (Compose's `transparentCopy`): what a missing shadow is
    /// interpolated as.
    pub fn transparent_copy(&self) -> ShapeShadow {
        ShapeShadow { color: Color::Transparent, brush: None, ..self.clone() }
    }
}

/// A shape's shadow of `color` (Compose's `Shadow(radius, color, …)` of ui.graphics.shadow): an unspecified color
/// black.
///
/// Kotlin: `Shadow(radius: Dp, color: Color = Color.Black, spread: Dp = 0.dp, offset: DpOffset = DpOffset.Zero, alpha: Float = 1f, blendMode: BlendMode = DefaultBlendMode)`
#[kompoz_runtime::named(type)]
pub fn ShapeShadow(
    radius: Dp,
    #[default(Color::Black)] color: Color,
    #[default(Dp(0.0))] spread: Dp,
    #[default(DpOffset::Zero)] offset: DpOffset,
    #[default(1.0)] alpha: f32,
    #[default(BlendMode::SrcOver)] blend_mode: BlendMode,
) -> ShapeShadow {
    let color = if color.is_specified() { color } else { Color::Black };
    ShapeShadow::new(radius, spread, offset, color, None, alpha, blend_mode)
}

/// A shape's shadow painted by `brush` (Compose's `Shadow(radius, brush, …)` of ui.graphics.shadow).
///
/// Kotlin: `Shadow(radius: Dp, brush: Brush, spread: Dp = 0.dp, offset: DpOffset = DpOffset.Zero, alpha: Float = 1f, blendMode: BlendMode = DefaultBlendMode)`
#[kompoz_runtime::named]
pub fn shape_shadow_of_brush(
    radius: Dp,
    brush: Brush,
    #[default(Dp(0.0))] spread: Dp,
    #[default(DpOffset::Zero)] offset: DpOffset,
    #[default(1.0)] alpha: f32,
    #[default(BlendMode::SrcOver)] blend_mode: BlendMode,
) -> ShapeShadow {
    ShapeShadow::new(radius, spread, offset, Color::Black, Some(brush), alpha, blend_mode)
}

/// Between two shapes' shadows (Compose's `lerp(Shadow?, Shadow?, t)` of ui.graphics.shadow): none for none and
/// none; a missing one as the other made transparent; the radius, spread, offset, color and alpha along, the brushes
/// interpolated (Compose's Interpolatable), the blend mode the nearer one's.
pub fn lerp_shape_shadow(a: Option<&ShapeShadow>, b: Option<&ShapeShadow>, t: f32) -> Option<ShapeShadow> {
    let (a, b) = match (a, b) {
        (None, None) => return None,
        (None, Some(b)) => (b.transparent_copy(), b.clone()),
        (Some(a), None) => (a.clone(), a.transparent_copy()),
        (Some(a), Some(b)) => (a.clone(), b.clone()),
    };
    let brush = lerp_brush_nullable(a.brush.as_ref(), b.brush.as_ref(), t);
    Some(ShapeShadow::new(
        lerp_dp(a.radius, b.radius, t),
        lerp_dp(a.spread, b.spread, t),
        DpOffset::new(lerp_dp(a.offset.x, b.offset.x, t), lerp_dp(a.offset.y, b.offset.y, t)),
        lerp_color(a.color, b.color, t),
        brush,
        lerp(a.alpha, b.alpha, t),
        if t < 0.5 { a.blend_mode } else { b.blend_mode },
    ))
}
