//! The policy a [`SmoothScaling`](crate::SmoothScaling) follows: the window widths its fluid values go between, the
//! floors that keep text and targets readable and hittable, the line length, the hysteresis of its size classes, how
//! its layouts reflow, and the window's least size; KompozR's standard profiles ([`SmoothScalingDefaults`]).

use kompoz_graphics::{Dp, DpSize, TextUnit, TextUnitType};
use kompoz_runtime::named;

/// Which target size a [`minimum_target_size`](crate::TargetModifiers::minimum_target_size) keeps: the touch one,
/// the pointer one, or as the last pointer under the `SmoothScaling` was (`Auto`: before any, touch on Android,
/// pointer elsewhere).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum TargetInput {
    #[default]
    Auto,
    Touch,
    Pointer,
}

/// What the window's least size is ([`SmoothScalingPolicy::window_min_size`]): what the content needs (its min
/// intrinsic size, the window's chrome added: [`FromContent`](WindowMinSize::FromContent)), a size of the app's
/// ([`WindowMinSize::Fixed`]), or none of KompozR's ([`Unset`](WindowMinSize::Unset)).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct WindowMinSize {
    kind: MinSizeKind,
    size: DpSize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum MinSizeKind {
    FromContent,
    Fixed,
    Unset,
}

impl WindowMinSize {
    /// As big as the content needs: its min intrinsic width, then its min intrinsic height at that width (a lazy
    /// list or a scroller needing nothing along the way it scrolls), with what is around it in the window.
    pub const FromContent: WindowMinSize = WindowMinSize { kind: MinSizeKind::FromContent, size: DpSize::Zero };
    /// None of KompozR's (the platform's own).
    pub const Unset: WindowMinSize = WindowMinSize { kind: MinSizeKind::Unset, size: DpSize::Zero };

    /// `size`, whatever the content needs.
    ///
    /// Kotlin: `Fixed(size: DpSize): WindowMinSize`
    pub const fn Fixed(size: DpSize) -> WindowMinSize {
        WindowMinSize { kind: MinSizeKind::Fixed, size }
    }

    /// Whether it is worked out from the content.
    pub fn is_from_content(&self) -> bool {
        self.kind == MinSizeKind::FromContent
    }

    /// The app's own size, if it is one.
    pub fn fixed_size(&self) -> Option<DpSize> {
        (self.kind == MinSizeKind::Fixed).then_some(self.size)
    }
}

/// What a [`SmoothScaling`](crate::SmoothScaling) follows (KompozR's own; its standards: [`SmoothScalingDefaults`]).
///
/// - `min_width`, `max_width`: the window widths a [`fluid`](crate::fluid) value goes from its least to its most
///   between (below and above: its ends, as CSS's `clamp()`).
/// - `min_text_size`: the floor of a fluid text size (its lower end raised to it); the system's font scale is applied
///   after, on top (sp), so the user's text size always wins.
/// - `touch_target`, `pointer_target`: the least target size for a finger and for a mouse or a pen
///   ([`minimum_target_size`](crate::TargetModifiers::minimum_target_size)); `input` says which.
/// - `max_line_length`: the most characters a line of text runs to
///   ([`readable_width`](crate::TargetModifiers::readable_width)).
/// - `hysteresis`: how far under a breakpoint the window must go before a size class goes back down
///   ([`current_smooth_window_size_class`](crate::current_smooth_window_size_class)).
/// - `reflow`: whether layouts that jump to new places in a reflow glide there
///   ([`smooth_reflow`](crate::ReflowModifiers::smooth_reflow), `AdaptiveRow`'s items); `jump_threshold`: how much
///   further than the window's own change a layout must move to count as jumping.
/// - `window_min_size`: the window's least size ([`WindowMinSize`]).
/// - `spacing_scale`: what fluid dp values (spacing, sizes) are multiplied by (a dense profile's less than 1), never
///   text or targets.
#[derive(Clone, PartialEq, Debug, kompoz_runtime::KotlinProperties)]
pub struct SmoothScalingPolicy {
    pub min_width: Dp,
    pub max_width: Dp,
    pub min_text_size: TextUnit,
    pub touch_target: Dp,
    pub pointer_target: Dp,
    pub max_line_length: i32,
    pub hysteresis: Dp,
    pub reflow: bool,
    pub jump_threshold: Dp,
    pub window_min_size: WindowMinSize,
    pub spacing_scale: f32,
    pub input: TargetInput,
}

/// A policy (every parameter's default the standard profile's: [`SmoothScalingDefaults::standard`]).
///
/// Kotlin: `SmoothScalingPolicy(minWidth: Dp = 360.dp, maxWidth: Dp = 1440.dp, minTextSize: TextUnit = 12.sp, touchTarget: Dp = 48.dp, pointerTarget: Dp = 24.dp, maxLineLength: Int = 75, hysteresis: Dp = 24.dp, reflow: Boolean = true, jumpThreshold: Dp = 8.dp, windowMinSize: WindowMinSize = WindowMinSize.FromContent, spacingScale: Float = 1f, input: TargetInput = TargetInput.Auto)`
#[named(type)]
pub fn SmoothScalingPolicy(
    #[default(Dp(360.0))] min_width: Dp,
    #[default(Dp(1440.0))] max_width: Dp,
    #[default(TextUnit::new(12.0, TextUnitType::Sp))] min_text_size: TextUnit,
    #[default(Dp(48.0))] touch_target: Dp,
    #[default(Dp(24.0))] pointer_target: Dp,
    #[default(75)] max_line_length: i32,
    #[default(Dp(24.0))] hysteresis: Dp,
    #[default(true)] reflow: bool,
    #[default(Dp(8.0))] jump_threshold: Dp,
    #[default(WindowMinSize::FromContent)] window_min_size: WindowMinSize,
    #[default(1.0)] spacing_scale: f32,
    #[default(TargetInput::Auto)] input: TargetInput,
) -> SmoothScalingPolicy {
    SmoothScalingPolicy {
        min_width,
        max_width,
        min_text_size,
        touch_target,
        pointer_target,
        max_line_length,
        hysteresis,
        reflow,
        jump_threshold,
        window_min_size,
        spacing_scale,
        input,
    }
}

impl Default for SmoothScalingPolicy {
    fn default() -> Self {
        SmoothScalingDefaults::standard()
    }
}

/// KompozR's standard profiles of [`SmoothScalingPolicy`] (its floors and ceilings; see the guide's "Smooth scaling").
pub struct SmoothScalingDefaults;

impl SmoothScalingDefaults {
    /// The standard: fluid between 360 dp (a small phone) and 1440 dp (a wide desktop's content); text at least
    /// 12 sp; targets 48 dp for a finger, 24 dp for a mouse (WCAG 2.2's 2.5.8 minimum); lines of 75 characters at
    /// most; size classes going back down 24 dp under their breakpoints; reflows glide (jumps past the window's own
    /// change by 8 dp); the window at least as big as its content needs.
    ///
    /// Kotlin: `standard(): SmoothScalingPolicy`
    pub fn standard() -> SmoothScalingPolicy {
        SmoothScalingPolicy {
            min_width: Dp(360.0),
            max_width: Dp(1440.0),
            min_text_size: TextUnit::new(12.0, TextUnitType::Sp),
            touch_target: Dp(48.0),
            pointer_target: Dp(24.0),
            max_line_length: 75,
            hysteresis: Dp(24.0),
            reflow: true,
            jump_threshold: Dp(8.0),
            window_min_size: WindowMinSize::FromContent,
            spacing_scale: 1.0,
            input: TargetInput::Auto,
        }
    }

    /// Phones and foldables: fluid between 320 and 840 dp (a small phone to an unfolded one), every target a
    /// finger's (48 dp).
    ///
    /// Kotlin: `phone(): SmoothScalingPolicy`
    pub fn phone() -> SmoothScalingPolicy {
        SmoothScalingPolicy {
            min_width: Dp(320.0),
            max_width: Dp(840.0),
            pointer_target: Dp(48.0),
            input: TargetInput::Touch,
            ..Self::standard()
        }
    }

    /// Desktop windows: fluid between 480 and 1920 dp.
    ///
    /// Kotlin: `desktop(): SmoothScalingPolicy`
    pub fn desktop() -> SmoothScalingPolicy {
        SmoothScalingPolicy { min_width: Dp(480.0), max_width: Dp(1920.0), ..Self::standard() }
    }

    /// Dense desktop tools (editors, tables): the desktop's range, fluid spacing and sizes at 0.8, a mouse's targets
    /// (24 dp) unless a finger touches; text's floor the same (readability isn't traded for density).
    ///
    /// Kotlin: `dense(): SmoothScalingPolicy`
    pub fn dense() -> SmoothScalingPolicy {
        SmoothScalingPolicy { spacing_scale: 0.8, ..Self::desktop() }
    }

    /// The platform's: [`phone`](Self::phone) on Android and iOS, [`desktop`](Self::desktop) on the desktops,
    /// [`standard`](Self::standard) on the web (a page is any size).
    ///
    /// Kotlin: `forPlatform(): SmoothScalingPolicy`
    pub fn for_platform() -> SmoothScalingPolicy {
        if cfg!(any(target_os = "android", target_os = "ios")) {
            Self::phone()
        } else if cfg!(target_arch = "wasm32") {
            Self::standard()
        } else {
            Self::desktop()
        }
    }
}
