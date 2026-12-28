//! What a ripple node shows (Compose's RippleNodeConfiguration.kt): its bounds, radius and color, and for each kind
//! of interaction how it shows it.
//!
//! Translated from Jetpack Compose's `androidx/compose/material3/ripple/RippleNodeConfiguration.kt` (Copyright 2026 The
//! Android Open Source Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see NOTICE).

use kompoz_animation::{AnimationSpec, FiniteAnimationSpec};
use kompoz_graphics::{ColorProducer, Dp, Shape};
use kompoz_runtime::named;
use std::sync::Arc;

/// The configuration of a ripple node made by [`create_ripple_modifier_node`](crate::create_ripple_modifier_node)
/// (Compose's RippleNodeConfiguration): `is_bounded` ripples are clipped to the component and spread from the press,
/// unbounded ones from its middle; to `radius` (unspecified: worked out of the component's size); in `color`, the
/// color of the component's text and icons usually, each interaction's configuration giving its alpha or look.
#[derive(Clone, Debug)]
pub struct RippleNodeConfiguration {
    pub is_bounded: bool,
    pub radius: Dp,
    pub color: ColorProducer,
    pub press_configuration: PressConfiguration,
    pub focus_configuration: FocusConfiguration,
    pub hover_configuration: HoverConfiguration,
    pub drag_configuration: DragConfiguration,
}

/// Compose's equals (an unspecified radius equal to itself, as Kotlin's value classes compare; the color's producer
/// the same one).
impl PartialEq for RippleNodeConfiguration {
    fn eq(&self, other: &Self) -> bool {
        self.is_bounded == other.is_bounded
            && self.radius.0.to_bits() == other.radius.0.to_bits()
            && self.color == other.color
            && self.press_configuration == other.press_configuration
            && self.focus_configuration == other.focus_configuration
            && self.hover_configuration == other.hover_configuration
            && self.drag_configuration == other.drag_configuration
    }
}

/// Compose's `RippleNodeConfiguration(isBounded, radius, color, pressConfiguration, focusConfiguration,
/// hoverConfiguration, dragConfiguration)`.
#[named(type)]
pub fn RippleNodeConfiguration(
    is_bounded: bool,
    radius: Dp,
    color: ColorProducer,
    press_configuration: PressConfiguration,
    focus_configuration: FocusConfiguration,
    hover_configuration: HoverConfiguration,
    drag_configuration: DragConfiguration,
) -> RippleNodeConfiguration {
    RippleNodeConfiguration {
        is_bounded,
        radius,
        color,
        press_configuration,
        focus_configuration,
        hover_configuration,
        drag_configuration,
    }
}

/// How a press shows (Compose's `RippleNodeConfiguration.PressConfiguration`): not at all, or as ripples at an
/// alpha (0 to 1).
///
/// Kotlin: `RippleNodeConfiguration.PressConfiguration`
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PressConfiguration {
    None,
    Opacity(f32),
}

/// How a hover shows (Compose's `RippleNodeConfiguration.HoverConfiguration`): not at all, or as a state layer at
/// an alpha.
///
/// Kotlin: `RippleNodeConfiguration.HoverConfiguration`
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum HoverConfiguration {
    None,
    Opacity(f32),
}

/// How a drag shows (Compose's `RippleNodeConfiguration.DragConfiguration`): not at all, or as a state layer at an
/// alpha.
///
/// Kotlin: `RippleNodeConfiguration.DragConfiguration`
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum DragConfiguration {
    None,
    Opacity(f32),
}

/// How focus shows (Compose's `RippleNodeConfiguration.FocusConfiguration`): not at all, as a state layer at an
/// alpha, or as an inset ring.
///
/// Kotlin: `RippleNodeConfiguration.FocusConfiguration`
#[derive(Clone, PartialEq, Debug)]
pub enum FocusConfiguration {
    None,
    Opacity(f32),
    InsetRing(InsetRing),
}

/// A focus shown as two strokes inside `shape`'s outline (Compose's
/// `RippleNodeConfiguration.FocusConfiguration.InsetRing`): the outer one `outer_stroke_inset` in from the outline,
/// `outer_stroke_width` wide, in `outer_stroke_color`; the inner one likewise; both growing from nothing as the
/// component gains focus (`focusing_animation_spec`) and back as it loses it (`unfocusing_animation_spec`).
///
/// Kotlin: `RippleNodeConfiguration.FocusConfiguration.InsetRing`
#[derive(Clone)]
pub struct InsetRing {
    pub shape: Arc<dyn Shape>,
    pub outer_stroke_inset: Dp,
    pub outer_stroke_width: Dp,
    pub outer_stroke_color: ColorProducer,
    pub inner_stroke_inset: Dp,
    pub inner_stroke_width: Dp,
    pub inner_stroke_color: ColorProducer,
    pub focusing_animation_spec: Arc<dyn FiniteAnimationSpec<f32>>,
    pub unfocusing_animation_spec: Arc<dyn FiniteAnimationSpec<f32>>,
}

/// Compose's `InsetRing(shape, outerStrokeInset, outerStrokeWidth, outerStrokeColor, innerStrokeInset,
/// innerStrokeWidth, innerStrokeColor, focusingAnimationSpec, unfocusingAnimationSpec)`.
#[allow(clippy::too_many_arguments)]
#[named(type)]
pub fn InsetRing(
    shape: Arc<dyn Shape>,
    outer_stroke_inset: Dp,
    outer_stroke_width: Dp,
    outer_stroke_color: ColorProducer,
    inner_stroke_inset: Dp,
    inner_stroke_width: Dp,
    inner_stroke_color: ColorProducer,
    focusing_animation_spec: Arc<dyn FiniteAnimationSpec<f32>>,
    unfocusing_animation_spec: Arc<dyn FiniteAnimationSpec<f32>>,
) -> InsetRing {
    InsetRing {
        shape,
        outer_stroke_inset,
        outer_stroke_width,
        outer_stroke_color,
        inner_stroke_inset,
        inner_stroke_width,
        inner_stroke_color,
        focusing_animation_spec,
        unfocusing_animation_spec,
    }
}

/// Compose's equals: the shapes and specs by theirs, the colors' producers the same ones.
impl PartialEq for InsetRing {
    fn eq(&self, other: &Self) -> bool {
        let focusing: (&dyn AnimationSpec<f32>, &dyn AnimationSpec<f32>) =
            (&*self.focusing_animation_spec, &*other.focusing_animation_spec);
        let unfocusing: (&dyn AnimationSpec<f32>, &dyn AnimationSpec<f32>) =
            (&*self.unfocusing_animation_spec, &*other.unfocusing_animation_spec);
        *self.shape == *other.shape
            && self.outer_stroke_inset == other.outer_stroke_inset
            && self.outer_stroke_width == other.outer_stroke_width
            && self.outer_stroke_color == other.outer_stroke_color
            && self.inner_stroke_inset == other.inner_stroke_inset
            && self.inner_stroke_width == other.inner_stroke_width
            && self.inner_stroke_color == other.inner_stroke_color
            && focusing.0 == focusing.1
            && unfocusing.0 == unfocusing.1
    }
}

impl std::fmt::Debug for InsetRing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InsetRing")
            .field("outer_stroke_inset", &self.outer_stroke_inset)
            .field("outer_stroke_width", &self.outer_stroke_width)
            .field("inner_stroke_inset", &self.inner_stroke_inset)
            .field("inner_stroke_width", &self.inner_stroke_width)
            .finish_non_exhaustive()
    }
}
