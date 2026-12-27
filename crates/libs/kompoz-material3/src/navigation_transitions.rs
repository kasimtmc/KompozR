//! Material 3's navigation transitions, as Compose's `NavigationTransitions.kt` (new in material3 1.6): the content
//! transforms of the [transition patterns](https://m3.material.io/styles/motion/transitions/transition-patterns) a
//! `DeferredAnimatedContent` (or an `AnimatedContent`) moves its destinations by — the horizontal shared axis
//! ([`HorizontalSharedAxisNavigationTransitions`]: forward, backward and a predictive back gesture's) for
//! destinations with a spatial or directional relationship, and fade through ([`FadeThroughNavigationTransitions`])
//! for those without (a bottom bar's tabs) — consistent with the system's cross-activity animations.
//!
//! Translated from Jetpack Compose's `androidx/compose/material3/NavigationTransitions.kt` (Copyright 2026 The Android
//! Open Source Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see NOTICE).

use crate::internal::back_handler::PredictiveBack;
use crate::material_theme::MaterialTheme;
use kompoz_animation::{
    ContentTransform, Easing, FiniteAnimationSpec, LinearEasing, MutableContentTransform, MutableTransformScope,
    TweenSpec, fade_in, fade_out, scale_in, scale_out, slide_in_horizontally, slide_out_horizontally, tween,
};
use kompoz_graphics::{Color, Density, Dp, IntOffset, IntSize};
use kompoz_navigationevent::NavigationEvent;
use kompoz_runtime::named_args;
use kompoz_ui::layout::TransformOrigin;
use std::rc::Rc;
use std::sync::Arc;

// ---- HorizontalSharedAxisNavigationTransitions -------------------------------------------------------------------

/// The horizontal shared axis navigation transforms of Material 3's motion (Compose's object
/// `HorizontalSharedAxisNavigationTransitions`): for destinations with a spatial or directional relationship
/// (forward and back through a hierarchy or a sequential flow), the one coming and the one going moving together
/// along the x axis — a fifth of the width — while they cross-fade. A unit value: `HorizontalSharedAxisNavigationTransitions.forward_transform()`.
#[derive(Clone, Copy, Debug)]
pub struct HorizontalSharedAxisNavigationTransitions;

impl HorizontalSharedAxisNavigationTransitions {
    const ScrimAlphaLight: f32 = 0.2;
    const ScrimAlphaDark: f32 = 0.8;
    const SlideFraction: f32 = 0.2;
    const TargetScaleDelta: f32 = 0.05;
    const BackwardTargetContentZIndex: f32 = -10.0;
    const PivotFractionXRightEdge: f32 = 0.5;
    const PivotFractionXDefault: f32 = 0.9;
    const FadeDurationMillis: i32 = 90;
    const FadeDelayMillis: i32 = 50;

    /// The cross-fade of both directions: 90 ms, linear, after 50 ms (Compose's private `FadeAnimationSpec`).
    fn fade_animation_spec() -> Arc<dyn FiniteAnimationSpec<f32>> {
        let spec: TweenSpec<f32> = named_args!(tween(
            duration_millis = Self::FadeDurationMillis,
            delay_millis = Self::FadeDelayMillis,
            easing = Arc::new(LinearEasing) as Arc<dyn Easing>,
        ));
        Arc::new(spec)
    }

    /// The scrim over the content coming back in a predictive back gesture: the scheme's scrim at 20% in a light
    /// theme, 80% in a dark one (its surface's text light: luminance over ½) (Compose's composable `scrimColor`).
    #[track_caller]
    pub fn scrim_color(&self) -> Color {
        let color_scheme = MaterialTheme::color_scheme();
        let is_dark = color_scheme.on_surface.luminance() > 0.5;
        named_args!(color_scheme.scrim.copy(alpha = if is_dark { Self::ScrimAlphaDark } else { Self::ScrimAlphaLight }))
    }

    /// A forward transition (Compose's `forwardTransform()`): the new destination slides in from a fifth of the
    /// width to the end and the old one out a fifth to the start, cross-fading.
    pub fn forward_transform(&self) -> ContentTransform {
        let enter =
            named_args!(slide_in_horizontally(initial_offset_x = |it: i32| (it as f32 * Self::SlideFraction) as i32))
                + named_args!(fade_in(animation_spec = Self::fade_animation_spec()));
        let exit =
            named_args!(slide_out_horizontally(target_offset_x = |it: i32| (-it as f32 * Self::SlideFraction) as i32))
                + named_args!(fade_out(animation_spec = Self::fade_animation_spec()));
        enter.together_with(exit)
    }

    /// The commit of a backward transition (Compose's `backwardTransform()`): the destination coming back slides in
    /// from a fifth of the width to the start and the one leaving out a fifth to the end (keeping the scale a
    /// predictive back gesture left it at, `scaleOut(targetScale = 1f)`), cross-fading; the one coming back drawn
    /// behind (z index −10).
    pub fn backward_transform(&self) -> ContentTransform {
        let enter =
            named_args!(slide_in_horizontally(initial_offset_x = |it: i32| (-it as f32 * Self::SlideFraction) as i32))
                + named_args!(fade_in(animation_spec = Self::fade_animation_spec()));
        let exit =
            named_args!(slide_out_horizontally(target_offset_x = |it: i32| (it as f32 * Self::SlideFraction) as i32))
                + named_args!(scale_out(target_scale = 1.0))
                + named_args!(fade_out(animation_spec = Self::fade_animation_spec()));
        let transform = enter.together_with(exit);
        transform.set_target_content_z_index(Self::BackwardTargetContentZIndex);
        transform
    }

    /// The gesture phase of a predictive back (Compose's `predictiveBackTransform(backEvent, density, scrimColor)`),
    /// of the latest event `back_event` gives: the destination leaving scales down as the gesture goes (by 15% of
    /// its eased progress, about a point 90% across — the middle for a swipe from the right edge) and follows the
    /// touch's vertical movement, damped to stay 8 dp in the display's bounds; the one coming back, under
    /// `scrim_color` (over its parent's size), 5% smaller still and a fifth of the width to the start, following the
    /// same vertical movement.
    ///
    /// Kotlin: `predictiveBackTransform(backEvent: () -> NavigationEvent, density: Density, scrimColor: Color): MutableContentTransform`
    pub fn predictive_back_transform(
        &self,
        back_event: impl Fn() -> NavigationEvent + 'static,
        density: Density,
        scrim_color: Color,
    ) -> MutableContentTransform {
        let display_bounds_margin_px = density.to_px(DisplayBoundsMargin);
        let back_event: Rc<dyn Fn() -> NavigationEvent> = Rc::new(back_event);
        let initial_touch_y = back_event().touch_y;

        named_args!(MutableContentTransform(
            target_veil_match_parent_size = true,
            block = move |m: &MutableContentTransform| {
                let initial_event = back_event.clone();
                m.initial_content_transform(move |s: &mut dyn MutableTransformScope, full_size: IntSize| {
                    let event = initial_event();
                    let raw_y_delta = event.touch_y - initial_touch_y;
                    let eased_progress = PredictiveBack::transform(event.progress);
                    let current_scale = 1.0 - (eased_progress * ScaleProgressMultiplier);
                    let pivot_fraction_x = match event.swipe_edge {
                        NavigationEvent::EDGE_RIGHT => Self::PivotFractionXRightEdge,
                        _ => Self::PivotFractionXDefault,
                    };

                    s.set_alpha(1.0);
                    s.set_scale(current_scale);
                    s.set_offset(calculate_slide_offset(
                        full_size,
                        current_scale,
                        raw_y_delta,
                        display_bounds_margin_px,
                        pivot_fraction_x,
                    ));
                });
                let target_event = back_event.clone();
                m.target_content_transform(move |s: &mut dyn MutableTransformScope, full_size: IntSize| {
                    let event = target_event();
                    let raw_y_delta = event.touch_y - initial_touch_y;
                    let eased_progress = PredictiveBack::transform(event.progress);
                    let base_scale = 1.0 - (eased_progress * ScaleProgressMultiplier);

                    s.set_alpha(1.0);
                    s.set_veil(scrim_color);
                    s.set_scale(base_scale - Self::TargetScaleDelta);
                    let vertical_offset =
                        calculate_slide_offset(full_size, base_scale, raw_y_delta, display_bounds_margin_px, 0.5);
                    s.set_offset(IntOffset::new(
                        (-Self::SlideFraction * full_size.width as f32) as i32,
                        vertical_offset.y,
                    ));
                });
            },
        ))
    }
}

// ---- FadeThroughNavigationTransitions ----------------------------------------------------------------------------

/// The fade through navigation transforms of Material 3's motion (Compose's object `FadeThroughNavigationTransitions`):
/// for destinations without a strong spatial or directional relationship (a bottom bar's tabs), the old one fading
/// out and growing a little, then the new one fading in from 80% of its size.
#[derive(Clone, Copy, Debug)]
pub struct FadeThroughNavigationTransitions;

impl FadeThroughNavigationTransitions {
    const FadeOutDurationMillis: i32 = 90;
    const FadeInDurationMillis: i32 = 210;
    const InitialScale: f32 = 0.8;
    const TargetScale: f32 = 1.05;

    /// A fade through (Compose's `transform()`): the new destination fades in over 210 ms after the old one's
    /// 90 ms fade out (both linear), scaling in from 80%; the old one scales out to 105%.
    pub fn transform(&self) -> ContentTransform {
        let linear = || Arc::new(LinearEasing) as Arc<dyn Easing>;
        let fade_in_spec: TweenSpec<f32> = named_args!(tween(
            duration_millis = Self::FadeInDurationMillis,
            delay_millis = Self::FadeOutDurationMillis,
            easing = linear(),
        ));
        let fade_out_spec: TweenSpec<f32> =
            named_args!(tween(duration_millis = Self::FadeOutDurationMillis, easing = linear()));
        let (fade_in_spec, fade_out_spec): (Arc<dyn FiniteAnimationSpec<f32>>, Arc<dyn FiniteAnimationSpec<f32>>) =
            (Arc::new(fade_in_spec), Arc::new(fade_out_spec));
        let enter = named_args!(fade_in(animation_spec = fade_in_spec))
            + named_args!(scale_in(initial_scale = Self::InitialScale));
        let exit = named_args!(fade_out(animation_spec = fade_out_spec))
            + named_args!(scale_out(target_scale = Self::TargetScale));
        enter.together_with(exit)
    }

    /// The gesture phase of a fade through's predictive back (Compose's `predictiveBackTransform(backEvent,
    /// density)`), of the latest event `back_event` gives: the destination leaving scales down about its center as
    /// the gesture goes (by 15% of its eased progress) and follows the touch's vertical movement, damped to stay
    /// 8 dp in the display's bounds; the one coming back stays hidden at 80% until the transition takes over.
    ///
    /// Kotlin: `predictiveBackTransform(backEvent: () -> NavigationEvent, density: Density): MutableContentTransform`
    pub fn predictive_back_transform(
        &self,
        back_event: impl Fn() -> NavigationEvent + 'static,
        density: Density,
    ) -> MutableContentTransform {
        let display_bounds_margin_px = density.to_px(DisplayBoundsMargin);
        let back_event: Rc<dyn Fn() -> NavigationEvent> = Rc::new(back_event);
        let initial_touch_y = back_event().touch_y;

        named_args!(MutableContentTransform(
            block = move |m: &MutableContentTransform| {
                let event_of = back_event.clone();
                m.initial_content_transform(move |s: &mut dyn MutableTransformScope, full_size: IntSize| {
                    let event = event_of();
                    let raw_y_delta = event.touch_y - initial_touch_y;
                    let eased_progress = PredictiveBack::transform(event.progress);
                    let current_scale = 1.0 - (eased_progress * ScaleProgressMultiplier);

                    s.set_alpha(1.0);
                    s.set_scale(current_scale);
                    s.set_transform_origin(TransformOrigin::Center);
                    s.set_offset(calculate_slide_offset(
                        full_size,
                        current_scale,
                        raw_y_delta,
                        display_bounds_margin_px,
                        0.5,
                    ));
                });
                m.target_content_transform(|s: &mut dyn MutableTransformScope, _: IntSize| {
                    s.set_alpha(0.0);
                    s.set_scale(Self::InitialScale);
                    s.set_transform_origin(TransformOrigin::Center);
                });
            }
        ))
    }
}

// ---- the math ----------------------------------------------------------------------------------------------------

/// How much a predictive back's eased progress scales the content down (Compose's private `ScaleProgressMultiplier`).
const ScaleProgressMultiplier: f32 = 0.15;

/// How far from the display's edges a content following the touch vertically stays (Compose's private
/// `DisplayBoundsMargin`).
const DisplayBoundsMargin: Dp = Dp(8.0);

/// The offset of a content `full_size` big scaled to `current_scale` (Compose's internal `calculateSlideOffset`):
/// across, what keeps it scaled about a point `pivot_fraction_x` across (its middle: none); down, the touch's
/// `raw_y_delta` damped ([`calculate_damped_vertical_offset`]). Truncated to whole px, as Kotlin's `toInt()`.
pub(crate) fn calculate_slide_offset(
    full_size: IntSize,
    current_scale: f32,
    raw_y_delta: f32,
    display_bounds_margin: f32,
    pivot_fraction_x: f32,
) -> IntOffset {
    let horizontal_offset_px = (1.0 - current_scale) * (pivot_fraction_x - 0.5) * full_size.width as f32;
    let vertical_offset_px =
        calculate_damped_vertical_offset(raw_y_delta, full_size.height as f32, current_scale, display_bounds_margin);
    IntOffset::new(horizontal_offset_px as i32, vertical_offset_px as i32)
}

/// How far a content `container_height` tall, scaled to `current_scale`, follows the touch's vertical movement
/// `raw_y_delta` (Compose's internal `calculateDampedVerticalOffset`): at most what its scaling freed at each side
/// less `display_bounds_margin`, reached as the movement goes to half the height, decelerating (quadratically);
/// in the movement's direction. Nothing for no height.
pub(crate) fn calculate_damped_vertical_offset(
    raw_y_delta: f32,
    container_height: f32,
    current_scale: f32,
    display_bounds_margin: f32,
) -> f32 {
    if container_height <= 0.0 {
        return 0.0;
    }
    let max_delta_y =
        (((container_height - (container_height * current_scale)) / 2.0) - display_bounds_margin).max(0.0);
    let delta_y_ratio = (raw_y_delta.abs() / (container_height / 2.0)).min(1.0);
    let interpolated_ratio = 1.0 - (1.0 - delta_y_ratio) * (1.0 - delta_y_ratio); // Quadratic decelerate
    let y_direction = if raw_y_delta < 0.0 { -1.0 } else { 1.0 };
    max_delta_y * interpolated_ratio * y_direction
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_damped_vertical_offset_decelerates_to_what_the_scaling_freed() {
        // 800 tall at 0.85: 60 freed at each side, less the 8 px margin: at most 52.
        assert_eq!(calculate_damped_vertical_offset(10.0, 0.0, 0.85, 8.0), 0.0);
        assert_eq!(calculate_damped_vertical_offset(0.0, 800.0, 0.85, 8.0), 0.0);
        assert!((calculate_damped_vertical_offset(400.0, 800.0, 0.85, 8.0) - 52.0).abs() < 1e-3);
        assert!((calculate_damped_vertical_offset(900.0, 800.0, 0.85, 8.0) - 52.0).abs() < 1e-3);
        // A quarter of the way (100 of 400): 1 − 0.75² of it; upwards, negative.
        let quarter = 52.0 * (1.0 - 0.75 * 0.75);
        assert!((calculate_damped_vertical_offset(-100.0, 800.0, 0.85, 8.0) + quarter).abs() < 1e-3);
        // Scaled less than the margin frees: none.
        assert_eq!(calculate_damped_vertical_offset(400.0, 100.0, 0.95, 8.0), 0.0);
    }

    #[test]
    fn the_slide_offset_keeps_the_pivot_and_truncates() {
        // 400 wide at 0.85 about 90% across: (0.15)(0.4)(400) = 24 to the end — 23.99… in floats, truncated to 23
        // as Kotlin's toInt does —; the middle: none.
        let size = IntSize::new(400, 800);
        assert_eq!(calculate_slide_offset(size, 0.85, 0.0, 8.0, 0.9), IntOffset::new(23, 0));
        assert_eq!(calculate_slide_offset(size, 0.85, 0.0, 8.0, 0.5), IntOffset::new(0, 0));
        // (−52 × (1 − 0.75²) = −22.75: −22, truncated towards 0 as Kotlin's toInt)
        assert_eq!(calculate_slide_offset(size, 0.85, -100.0, 8.0, 0.5), IntOffset::new(0, -22));
    }
}
