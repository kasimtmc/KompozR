//! KompozR's own animated slider thumbs, for a slider's `thumb` slot (`Slider(state, …, thumb = { SunThumb(source)
//! })`, a range slider's `startThumb` and `endThumb`): a sun whose rays turn and pulse ([`SunThumb`]), a dot with a
//! halo rippling out of it ([`HaloThumb`]) and a Material shape turning slowly that morphs into another while held
//! ([`MorphThumb`]). Each reacts to its interaction source — pressed or dragged, it grows (the sun's rays reach
//! further) — and is drawn in the slider colors' thumb color (faded when not enabled), with a hand pointer over it,
//! as Compose's `SliderDefaults.Thumb`. Defaults: [`MotionThumbDefaults`].
//!
//! Their motion is infinite transitions': under a [`MotionDurationScale`](kompoz_ui::MotionDurationScale) of 0 (the
//! system's animations off) they stand still in their resting pose, reacting to a press all the same.

use kompoz_animation::{
    InfiniteRepeatableSpec, LinearEasing, RepeatMode, StartOffset, TweenSpec, animate_float_as_state,
    remember_infinite_transition, tween,
};
use kompoz_foundation::Canvas;
use kompoz_foundation::interaction::MutableInteractionSource;
use kompoz_foundation::prelude::*;
use kompoz_graphics::{Color, Dp, DpSize, MaterialShapes, Matrix, Morph, Offset, Path, RoundedPolygon, StrokeCap};
use kompoz_material3::{SliderColors, SliderDefaults};
use kompoz_runtime::{State, kompozable, named_args, remember_keyed};
use kompoz_ui::Modifier;
use kompoz_ui::draw::DrawScope;
use kompoz_ui::platform::PointerIcon;
use std::f32::consts::PI;
use std::sync::Arc;

/// How a [`SunThumb`]'s rays move.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum SunRayMotion {
    /// They stand still.
    Static,
    /// They turn round the sun.
    Rotate,
    /// They grow longer and back.
    Pulse,
    /// They turn and pulse.
    #[default]
    RotateAndPulse,
}

impl SunRayMotion {
    fn rotates(self) -> bool {
        matches!(self, SunRayMotion::Rotate | SunRayMotion::RotateAndPulse)
    }
    fn pulses(self) -> bool {
        matches!(self, SunRayMotion::Pulse | SunRayMotion::RotateAndPulse)
    }
}

/// The animated thumbs' defaults (KompozR's own): their sizes and timings. A value, as Compose's defaults objects
/// are: `MotionThumbDefaults.SunThumbSize`.
pub struct MotionThumbDefaults;

#[allow(non_upper_case_globals)]
impl MotionThumbDefaults {
    /// A sun thumb's size: 28 dp square (its rays reach its edge at rest).
    pub const SunThumbSize: DpSize = DpSize { width: Dp(28.0), height: Dp(28.0) };

    /// A sun's rays: 8.
    pub const SunRayCount: i32 = 8;

    /// A ray's length at rest: 4 dp.
    pub const SunRayLength: Dp = Dp(4.0);

    /// A ray's width: 2 dp, its ends round.
    pub const SunRayWidth: Dp = Dp(2.0);

    /// The room between the sun and its rays: 2.5 dp.
    pub const SunRayGap: Dp = Dp(2.5);

    /// A whole turn of a sun's rays: 8 s.
    pub const RotationDurationMillis: i32 = 8000;

    /// A pulse there and back: 1.4 s.
    pub const PulseDurationMillis: i32 = 1400;

    /// A halo thumb's size: 24 dp square, the dot half of it at rest.
    pub const HaloThumbSize: DpSize = DpSize { width: Dp(24.0), height: Dp(24.0) };

    /// A halo's ripple out of the dot: 1.6 s.
    pub const HaloDurationMillis: i32 = 1600;

    /// A morph thumb's size: 24 dp square.
    pub const MorphThumbSize: DpSize = DpSize { width: Dp(24.0), height: Dp(24.0) };

    /// A morph thumb's slow turn: 10 s.
    pub const MorphRotationDurationMillis: i32 = 10000;
}

/// The thumb's color in the slider's colors (Compose's `SliderColors.thumbColor(enabled)`).
fn thumb_color(colors: &SliderColors, enabled: bool) -> Color {
    if enabled { colors.thumb_color } else { colors.disabled_thumb_color }
}

/// How far the thumb is held (0 at rest, 1 pressed or dragged), sprung between them.
#[track_caller]
fn remember_held(interaction_source: &MutableInteractionSource) -> State<f32> {
    let pressed = interaction_source.collect_is_pressed_as_state();
    let dragged = interaction_source.collect_is_dragged_as_state();
    animate_float_as_state(if pressed.value() || dragged.value() { 1.0 } else { 0.0 })
}

/// A linear round 0..1 every `millis`, for ever (at its end, 1, where animations are off).
fn round_spec(millis: i32) -> InfiniteRepeatableSpec<f32> {
    let animation: TweenSpec<f32> =
        named_args!(tween(duration_millis = millis.max(1), easing = Arc::new(LinearEasing)));
    InfiniteRepeatableSpec::new(animation, RepeatMode::Restart, StartOffset::default())
}

/// A pulse from its peak (1) to rest (0) and back, `millis` there and back (at rest where animations are off).
fn pulse_spec(millis: i32) -> InfiniteRepeatableSpec<f32> {
    let animation: TweenSpec<f32> = named_args!(tween(duration_millis = (millis / 2).max(1)));
    InfiniteRepeatableSpec::new(animation, RepeatMode::Reverse, StartOffset::default())
}

/// The thumb's box: `thumb_size`, hovered into the source, a hand over it (Compose's thumb's).
fn thumb_modifier(modifier: Modifier, interaction_source: &MutableInteractionSource, thumb_size: DpSize) -> Modifier {
    modifier.size_dp(thumb_size).hoverable(interaction_source.clone()).pointer_hover_icon(PointerIcon::Hand)
}

// ---- Sun -----------------------------------------------------------------------------------------------------------

/// A sun's drawing in px: the sun's radius, where its rays start and how long they are, how wide.
#[derive(Clone, Copy, PartialEq, Debug)]
struct SunGeometry {
    core: f32,
    ray_from: f32,
    ray_length: f32,
    ray_width: f32,
}

/// The sun in a box of `extent` px (its smaller side) with rays `length` long and `width` wide `gap` from it: at rest
/// its rays end at the box's edge (their round caps in it); `held` (0..1) swells it a seventh and its rays half again,
/// `pulse` (0..1) lengthens the rays by up to 40%.
fn sun_geometry(extent: f32, length: f32, width: f32, gap: f32, held: f32, pulse: f32) -> SunGeometry {
    let outer = extent / 2.0 - width / 2.0;
    let core_at_rest = (outer - length - gap).max(extent / 8.0);
    let core = core_at_rest * (1.0 + held / 7.0);
    let ray_from = core + gap;
    let ray_length = length * (1.0 + 0.5 * held) * (1.0 + 0.4 * pulse);
    SunGeometry { core, ray_from, ray_length, ray_width: width }
}

/// Draws the sun about the middle: its disc and `count` rays, the first `turn` degrees round from 12 o'clock.
fn draw_sun(d: &mut DrawScope, g: SunGeometry, count: i32, turn: f32, color: Color) {
    let center = d.center();
    named_args!(d.draw_circle(color, radius = g.core, center = center));
    let count = count.max(0);
    for i in 0..count {
        let a = (turn - 90.0).to_radians() + i as f32 * 2.0 * PI / count as f32;
        let (cos, sin) = (a.cos(), a.sin());
        let from = Offset::new(center.x + g.ray_from * cos, center.y + g.ray_from * sin);
        let to =
            Offset::new(center.x + (g.ray_from + g.ray_length) * cos, center.y + (g.ray_from + g.ray_length) * sin);
        named_args!(d.draw_line(color, from, to, stroke_width = g.ray_width, cap = StrokeCap::Round));
    }
}

/// A sun thumb (KompozR's own): a disc with `ray_count` short rays round it (`ray_length` long, `ray_width` wide,
/// `ray_gap` from it), its rays moving as `ray_motion` says — turning once every `rotation_duration_millis`, pulsing
/// longer and back every `pulse_duration_millis` —, in the colors' thumb color (faded when not `enabled`). Pressed or
/// dragged (its `interaction_source`'s), the sun swells and its rays reach further. `thumb_size` (28 dp) square
/// unless the modifier sizes it; a hand over it.
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn SunThumb(
    interaction_source: MutableInteractionSource,
    #[default(Modifier)] modifier: Modifier,
    #[default(SliderDefaults.colors())] colors: SliderColors,
    #[default(true)] enabled: bool,
    #[default(MotionThumbDefaults::SunThumbSize)] thumb_size: DpSize,
    #[default(MotionThumbDefaults::SunRayCount)] ray_count: i32,
    #[default(MotionThumbDefaults::SunRayLength)] ray_length: Dp,
    #[default(MotionThumbDefaults::SunRayWidth)] ray_width: Dp,
    #[default(MotionThumbDefaults::SunRayGap)] ray_gap: Dp,
    #[default(SunRayMotion::RotateAndPulse)] ray_motion: SunRayMotion,
    #[default(MotionThumbDefaults::RotationDurationMillis)] rotation_duration_millis: i32,
    #[default(MotionThumbDefaults::PulseDurationMillis)] pulse_duration_millis: i32,
) {
    let held = remember_held(&interaction_source);
    let transition = remember_infinite_transition();
    let turn = transition.animate_float(0.0, 360.0, round_spec(rotation_duration_millis));
    let pulse = transition.animate_float(1.0, 0.0, pulse_spec(pulse_duration_millis));
    let color = thumb_color(&colors, enabled);
    Canvas(thumb_modifier(modifier, &interaction_source, thumb_size), move |d| {
        let size = d.size();
        let pulse = if ray_motion.pulses() { pulse.value() } else { 0.0 };
        let turn = if ray_motion.rotates() { turn.value() } else { 0.0 };
        let g = sun_geometry(
            size.width.min(size.height),
            d.to_px(ray_length),
            d.to_px(ray_width),
            d.to_px(ray_gap),
            held.value(),
            pulse,
        );
        draw_sun(d, g, ray_count, turn, color);
    });
}

// ---- Halo ----------------------------------------------------------------------------------------------------------

/// A halo thumb (KompozR's own): a dot of the colors' thumb color (faded when not `enabled`) with a halo rippling
/// out of it to the thumb's edge and fading, every `halo_duration_millis`. Pressed or dragged, the dot swells and its
/// halo glows stronger. `thumb_size` (24 dp) square unless the modifier sizes it; a hand over it.
#[kompozable]
pub fn HaloThumb(
    interaction_source: MutableInteractionSource,
    #[default(Modifier)] modifier: Modifier,
    #[default(SliderDefaults.colors())] colors: SliderColors,
    #[default(true)] enabled: bool,
    #[default(MotionThumbDefaults::HaloThumbSize)] thumb_size: DpSize,
    #[default(MotionThumbDefaults::HaloDurationMillis)] halo_duration_millis: i32,
) {
    let held = remember_held(&interaction_source);
    let transition = remember_infinite_transition();
    let ripple = transition.animate_float(0.0, 1.0, round_spec(halo_duration_millis));
    let color = thumb_color(&colors, enabled);
    Canvas(thumb_modifier(modifier, &interaction_source, thumb_size), move |d| {
        let size = d.size();
        let center = d.center();
        let outer = size.width.min(size.height) / 2.0;
        let held = held.value();
        let dot = outer * (0.5 + 0.18 * held);
        // (the ripple from the dot's edge to the thumb's, fading as it goes: gone at its end, so at rest none)
        let t = ripple.value();
        let reach = dot + (outer - dot) * t;
        let alpha = (1.0 - t) * (0.35 + 0.25 * held);
        if alpha > 0.0 {
            named_args!(d.draw_circle(color, radius = reach, center = center, alpha = alpha));
        }
        // (a steady glow while held)
        if held > 0.0 {
            named_args!(d.draw_circle(color, radius = outer, center = center, alpha = 0.16 * held));
        }
        named_args!(d.draw_circle(color, radius = dot, center = center));
    });
}

// ---- Morph ---------------------------------------------------------------------------------------------------------

/// A morph thumb (KompozR's own): `shape` (a Material shape: the 9-sided cookie by default) in the colors' thumb color
/// (faded when not `enabled`), turning once every `rotation_duration_millis` where `rotates`, morphing into
/// `pressed_shape` (the sunny one) while pressed or dragged, and growing a little. `thumb_size` (24 dp) square unless
/// the modifier sizes it; a hand over it.
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn MorphThumb(
    interaction_source: MutableInteractionSource,
    #[default(Modifier)] modifier: Modifier,
    #[default(SliderDefaults.colors())] colors: SliderColors,
    #[default(true)] enabled: bool,
    #[default(MotionThumbDefaults::MorphThumbSize)] thumb_size: DpSize,
    #[default(MaterialShapes::Cookie9Sided().clone())] shape: RoundedPolygon,
    #[default(MaterialShapes::Sunny().clone())] pressed_shape: RoundedPolygon,
    #[default(true)] rotates: bool,
    #[default(MotionThumbDefaults::MorphRotationDurationMillis)] rotation_duration_millis: i32,
) {
    let held = remember_held(&interaction_source);
    let transition = remember_infinite_transition();
    let turn = transition.animate_float(0.0, 360.0, round_spec(rotation_duration_millis));
    let (from, to) = (shape.clone(), pressed_shape.clone());
    let morph = remember_keyed((shape, pressed_shape), move || Arc::new(Morph::new(from, to)));
    let color = thumb_color(&colors, enabled);
    Canvas(thumb_modifier(modifier, &interaction_source, thumb_size), move |d| {
        let size = d.size();
        let held = held.value();
        let extent = size.width.min(size.height) * (0.86 + 0.14 * held);
        let path = morph_path(&morph, held.clamp(0.0, 1.0), extent, d.center());
        let turn = if rotates { turn.value() } else { 0.0 };
        let pivot = d.center();
        d.rotate_with(turn, pivot, |d| d.draw_path(&path, color));
    });
}

/// The morph at `progress` as a path `extent` px across, centered on `center`.
fn morph_path(morph: &Morph, progress: f32, extent: f32, center: Offset) -> Path {
    let mut path = morph.to_path(progress, 0);
    let mut m = Matrix::new();
    m.scale(extent, extent, 1.0);
    path.transform(&m);
    let bounds = path.get_bounds();
    path.translate(center - bounds.center());
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sun_fits_its_thumb_at_rest_and_reaches_out_when_held() {
        // 28 px, rays 4 long and 2 wide 2.5 from the sun: their caps end at the edge at rest.
        let g = sun_geometry(28.0, 4.0, 2.0, 2.5, 0.0, 0.0);
        assert!((g.ray_from + g.ray_length + g.ray_width / 2.0 - 14.0).abs() < 1e-4, "{g:?}");
        assert!((g.core - 6.5).abs() < 1e-4);
        // Held: a seventh bigger, its rays half again as long; pulsing: longer still.
        let held = sun_geometry(28.0, 4.0, 2.0, 2.5, 1.0, 0.0);
        assert!((held.core - 6.5 * 8.0 / 7.0).abs() < 1e-4 && (held.ray_length - 6.0).abs() < 1e-4);
        assert!(sun_geometry(28.0, 4.0, 2.0, 2.5, 0.0, 1.0).ray_length > g.ray_length);
        assert!(SunRayMotion::RotateAndPulse.rotates() && SunRayMotion::RotateAndPulse.pulses());
        assert!(!SunRayMotion::Static.rotates() && !SunRayMotion::Static.pulses());
        assert!(SunRayMotion::Pulse.pulses() && !SunRayMotion::Pulse.rotates());
    }
}
