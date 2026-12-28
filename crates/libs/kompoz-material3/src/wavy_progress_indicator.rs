//! Material 3 Expressive's wavy progress indicators, as Compose's WavyProgressIndicator.kt (material3 1.6): a bar
//! ([`LinearWavyProgressIndicator`]) and a ring ([`CircularWavyProgressIndicator`]) whose progress waves — its
//! amplitude a function of the progress (by default a wave between 10% and 95%), animated as it changes, the waves
//! moving along —, indeterminate while their progress is not finite (and handing off to the progress once it is
//! known), and their endless forms ([`IndeterminateLinearWavyProgressIndicator`],
//! [`IndeterminateCircularWavyProgressIndicator`]: Kotlin's overloads without a progress, which draw through the
//! same modifiers with a progress of NaN); [`WavyProgressIndicatorDefaults`].
//!
//! The drawing is the internal modifiers' (internal/linear_wavy_progress_modifiers.rs,
//! internal/circular_wavy_progress_modifiers.rs); their nodes run the indeterminate cycle themselves on an
//! animation clock (`animate_indeterminate_cycle`).
//!
//! Closely adapted, in whole or in part, from Jetpack Compose's `androidx/compose/material3/WavyProgressIndicator.kt`
//! (Copyright 2024 The Android Open Source Project, Apache License 2.0); changed: translated to Rust and adapted for
//! KompozR (see NOTICE).

use crate::internal::accessibility_util::IncreaseVerticalSemanticsBounds;
use crate::internal::circular_wavy_progress_modifiers::CircularWavyProgressModifiers;
use crate::internal::linear_wavy_progress_modifiers::LinearWavyProgressModifiers;
use crate::progress_indicator::fast_coerce_in;
use crate::tokens::{
    CircularProgressIndicatorTokens, LinearProgressIndicatorTokens, MotionTokens, ProgressIndicatorTokens,
};
use kompoz_animation::{
    AnimationScope, AnimationSpec, AnimationState, AnimationVector1D, LinearEasing, TweenSpec, infinite_repeatable,
    tween,
};
use kompoz_coroutines::{catch_cancellation, current_coroutine_context, snapshot_flow};
use kompoz_foundation::prelude::*;
use kompoz_graphics::{Color, Dp, Stroke, StrokeCap, StrokeJoin};
use kompoz_runtime::{kompozable, named_args, remember_keyed};
use kompoz_ui::platform::LocalDensity;
use kompoz_ui::semantics::ProgressBarRangeInfo;
use kompoz_ui::{Modifier, MotionDurationScale};
use std::rc::Rc;
use std::sync::Arc;

/// A wavy indicator's amplitude of its progress (Compose's `amplitude: (progress: Float) -> Float`): 0 (flat) to 1
/// (the most the indicator's height allows); given NaN while the indicator is indeterminate.
pub type AmplitudeFunction = Rc<dyn Fn(f32) -> f32>;

/// A progress's accessibility range (both determinate indicators' semantics): indeterminate while it is not finite,
/// else kept in 0..1.
fn progress_bar_range_info(current_progress: f32) -> ProgressBarRangeInfo {
    if !current_progress.is_finite() {
        ProgressBarRangeInfo::Indeterminate
    } else {
        ProgressBarRangeInfo::new(fast_coerce_in(current_progress, 0.0, 1.0), 0.0..=1.0, 0)
    }
}

/// Kotlin's `{ Float.NaN }`: the endless indicators' progress, one function (a lambda capturing nothing is one
/// instance in Kotlin, so their element stays equal across recompositions).
fn indeterminate_progress() -> Rc<dyn Fn() -> f32> {
    kompoz_runtime::tls::thread_local! {
        static INDETERMINATE_PROGRESS: Rc<dyn Fn() -> f32> = Rc::new(|| f32::NAN);
    }
    INDETERMINATE_PROGRESS.with(Rc::clone)
}

/// Kotlin's `{ amplitude }` given to the modifier by the endless indicators: remembered by its amplitude, as Compose's
/// compiler remembers a lambda capturing a stable value (a new one only when the amplitude changes, so the node's
/// draw cache is not built again on each recomposition).
#[kompozable]
fn constant_amplitude(amplitude: f32) -> AmplitudeFunction {
    remember_keyed(amplitude, move || -> AmplitudeFunction { Rc::new(move |_| amplitude) })
}

// ---- LinearWavyProgressIndicator --------------------------------------------------------------------------------

/// A determinate linear wavy progress indicator (Compose's `LinearWavyProgressIndicator(progress: () -> Float,
/// …)`): `progress()` of the way (kept in 0..1) in `color` (`stroke`), a wave of `amplitude(progress)` (0..1,
/// animated as it changes) `wavelength` long moving `wave_speed` a second (None: Kotlin's default, `wavelength`: a
/// wavelength a second); its `track_color` track (`track_stroke`) `gap_size` away, ending in a stop indicator of at
/// most `stop_size`. A progress that is not finite (NaN, an infinity) draws an indeterminate indicator — two lines
/// chasing along, waves [`WavyProgressIndicatorDefaults::LinearIndeterminateWavelength`] long moving one
/// wavelength a second, `amplitude` given NaN — until the progress is known: the lines then leave the track and the
/// indicator animates from no progress to it. 240 by 10 dp unless the modifier sizes it, clipped to its bounds; its
/// semantics bounds 10 dp taller at each side (a screen reader's minimum), a progress in 0..1 (indeterminate while
/// it is not finite).
///
/// Kotlin: `LinearWavyProgressIndicator(progress: () -> Float, stopSize: Dp, amplitude: (progress: Float) -> Float)`
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn LinearWavyProgressIndicator(
    progress: impl Fn() -> f32 + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(WavyProgressIndicatorDefaults::indicator_color())] color: Color,
    #[default(WavyProgressIndicatorDefaults::track_color())] track_color: Color,
    #[default(WavyProgressIndicatorDefaults::linear_indicator_stroke())] stroke: Stroke,
    #[default(WavyProgressIndicatorDefaults::linear_track_stroke())] track_stroke: Stroke,
    #[default(WavyProgressIndicatorDefaults::LinearIndicatorTrackGapSize)] gap_size: Dp,
    #[default(WavyProgressIndicatorDefaults::LinearTrackStopIndicatorSize)] stop_size: Dp,
    #[default(WavyProgressIndicatorDefaults::indicator_amplitude())] amplitude: AmplitudeFunction,
    #[default(WavyProgressIndicatorDefaults::LinearDeterminateWavelength)] wavelength: Dp,
    #[default(None)] wave_speed: Option<Dp>,
) {
    let wave_speed = wave_speed.unwrap_or(wavelength); // Match to 1 wavelength per second
    let progress: Rc<dyn Fn() -> f32> = Rc::new(progress);
    let semantics_progress = progress.clone();
    Spacer(
        modifier
            .then(IncreaseVerticalSemanticsBounds())
            .semantics_with(true, move |c| c.set_progress_bar_range_info(progress_bar_range_info(semantics_progress())))
            .size_wh(
                WavyProgressIndicatorDefaults::LinearContainerWidth,
                WavyProgressIndicatorDefaults::LinearContainerHeight,
            )
            .clip_to_bounds()
            .linear_wavy_progress_indicator(
                progress,
                color,
                track_color,
                stroke,
                track_stroke,
                gap_size,
                stop_size,
                amplitude,
                wavelength,
                wave_speed,
                // (Kotlin's defaults of the modifier's indeterminate wave: the indeterminate wavelength, a wavelength
                // a second)
                WavyProgressIndicatorDefaults::LinearIndeterminateWavelength,
                WavyProgressIndicatorDefaults::LinearIndeterminateWavelength,
            ),
    );
}

/// An indeterminate linear wavy progress indicator (Compose's `LinearWavyProgressIndicator(modifier, …,
/// amplitude: Float, …)`): two lines in `color` chasing along a `track_color` track forever (1.75 s a round, as
/// [`IndeterminateLinearProgressIndicator`](crate::IndeterminateLinearProgressIndicator)'s), waving by `amplitude`
/// (kept in 0..1) with waves `wavelength` long moving `wave_speed` a second (None: `wavelength`). Drawn as the
/// determinate one is with a progress of NaN (no stop indicator). It tells accessibility an indeterminate progress.
///
/// Kotlin: `LinearWavyProgressIndicator(modifier: Modifier, amplitude: Float)`
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn IndeterminateLinearWavyProgressIndicator(
    #[default(Modifier)] modifier: Modifier,
    #[default(WavyProgressIndicatorDefaults::indicator_color())] color: Color,
    #[default(WavyProgressIndicatorDefaults::track_color())] track_color: Color,
    #[default(WavyProgressIndicatorDefaults::linear_indicator_stroke())] stroke: Stroke,
    #[default(WavyProgressIndicatorDefaults::linear_track_stroke())] track_stroke: Stroke,
    #[default(WavyProgressIndicatorDefaults::LinearIndicatorTrackGapSize)] gap_size: Dp,
    #[default(1.0)] amplitude: f32,
    #[default(WavyProgressIndicatorDefaults::LinearIndeterminateWavelength)] wavelength: Dp,
    #[default(None)] wave_speed: Option<Dp>,
) {
    let wave_speed = wave_speed.unwrap_or(wavelength); // Match to 1 wavelength per second
    let amplitude = constant_amplitude(amplitude);
    Spacer(
        modifier
            .then(IncreaseVerticalSemanticsBounds())
            .progress_semantics_indeterminate()
            .size_wh(
                WavyProgressIndicatorDefaults::LinearContainerWidth,
                WavyProgressIndicatorDefaults::LinearContainerHeight,
            )
            .clip_to_bounds()
            .linear_wavy_progress_indicator(
                indeterminate_progress(),
                color,
                track_color,
                stroke,
                track_stroke,
                gap_size,
                Dp(0.0),
                amplitude,
                wavelength,
                wave_speed,
                wavelength,
                wave_speed,
            ),
    );
}

// ---- CircularWavyProgressIndicator ------------------------------------------------------------------------------

/// A determinate circular wavy progress indicator (Compose's `CircularWavyProgressIndicator(progress: () ->
/// Float, …)`): from 12 o'clock clockwise `progress()` of the ring (kept in 0..1) in `color` (`stroke`), waving by
/// `amplitude(progress)` (0..1, animated as it changes) with about `wavelength` long waves (a whole number of them
/// round the ring) moving `wave_speed` a second (None: `wavelength`); the rest of a plain ring in `track_color`
/// (`track_stroke`) `gap_size` away. A progress that is not finite draws an indeterminate indicator (an arc
/// growing and shrinking as it turns, `amplitude` given NaN) until the progress is known: the indicator then turns
/// back to 12 o'clock while it animates to it. 48 dp across unless the modifier sizes it; a progress in 0..1 to
/// accessibility (indeterminate while it is not finite).
///
/// Kotlin: `CircularWavyProgressIndicator(progress: () -> Float, amplitude: (progress: Float) -> Float)`
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn CircularWavyProgressIndicator(
    progress: impl Fn() -> f32 + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(WavyProgressIndicatorDefaults::indicator_color())] color: Color,
    #[default(WavyProgressIndicatorDefaults::track_color())] track_color: Color,
    #[default(WavyProgressIndicatorDefaults::circular_indicator_stroke())] stroke: Stroke,
    #[default(WavyProgressIndicatorDefaults::circular_track_stroke())] track_stroke: Stroke,
    #[default(WavyProgressIndicatorDefaults::CircularIndicatorTrackGapSize)] gap_size: Dp,
    #[default(WavyProgressIndicatorDefaults::indicator_amplitude())] amplitude: AmplitudeFunction,
    #[default(WavyProgressIndicatorDefaults::CircularWavelength)] wavelength: Dp,
    #[default(None)] wave_speed: Option<Dp>,
) {
    let wave_speed = wave_speed.unwrap_or(wavelength); // Match to 1 wavelength per second
    let progress: Rc<dyn Fn() -> f32> = Rc::new(progress);
    let semantics_progress = progress.clone();
    Spacer(
        modifier
            .size(WavyProgressIndicatorDefaults::CircularContainerSize)
            .circular_wavy_progress_indicator(
                progress,
                color,
                track_color,
                stroke,
                track_stroke,
                gap_size,
                amplitude,
                wavelength,
                wave_speed,
            )
            .semantics_with(true, move |c| {
                c.set_progress_bar_range_info(progress_bar_range_info(semantics_progress()))
            }),
    );
}

/// An indeterminate circular wavy progress indicator (Compose's `CircularWavyProgressIndicator(modifier, …,
/// amplitude: Float, …)`): an arc in `color` growing from a tenth of the ring to 87% and back each 6 s as it turns
/// (as [`IndeterminateCircularProgressIndicator`](crate::IndeterminateCircularProgressIndicator)'s), waving by
/// `amplitude` (kept in 0..1); its `track_color` track the rest of the ring. Drawn as the determinate one is with a
/// progress of NaN, in a box telling accessibility an indeterminate progress.
///
/// Kotlin: `CircularWavyProgressIndicator(modifier: Modifier, amplitude: Float)`
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn IndeterminateCircularWavyProgressIndicator(
    #[default(Modifier)] modifier: Modifier,
    #[default(WavyProgressIndicatorDefaults::indicator_color())] color: Color,
    #[default(WavyProgressIndicatorDefaults::track_color())] track_color: Color,
    #[default(WavyProgressIndicatorDefaults::circular_indicator_stroke())] stroke: Stroke,
    #[default(WavyProgressIndicatorDefaults::circular_track_stroke())] track_stroke: Stroke,
    #[default(WavyProgressIndicatorDefaults::CircularIndicatorTrackGapSize)] gap_size: Dp,
    #[default(1.0)] amplitude: f32,
    #[default(WavyProgressIndicatorDefaults::CircularWavelength)] wavelength: Dp,
    #[default(None)] wave_speed: Option<Dp>,
) {
    let wave_speed = wave_speed.unwrap_or(wavelength); // Match to 1 wavelength per second
    let amplitude = constant_amplitude(amplitude);
    Box(
        modifier =
            modifier.size(WavyProgressIndicatorDefaults::CircularContainerSize).progress_semantics_indeterminate(),
        content = move || {
            Spacer(Modifier.fill_max_size().circular_wavy_progress_indicator(
                indeterminate_progress(),
                color,
                track_color,
                stroke.clone(),
                track_stroke.clone(),
                gap_size,
                amplitude.clone(),
                wavelength,
                wave_speed,
            ));
        },
    );
}

// ---- WavyProgressIndicatorDefaults ------------------------------------------------------------------------------

/// The wavy progress indicators' defaults (Compose's `WavyProgressIndicatorDefaults`): its properties associated
/// items.
pub struct WavyProgressIndicatorDefaults;

#[allow(non_snake_case)]
impl WavyProgressIndicatorDefaults {
    /// The spec to animate a progress with (Compose's `ProgressAnimationSpec`): 500 ms, linear.
    pub fn ProgressAnimationSpec() -> Arc<dyn AnimationSpec<f32>> {
        let spec: TweenSpec<f32> = named_args!(tween(
            duration_millis = MotionTokens::DurationLong2 as i32,
            easing = Arc::new(MotionTokens::EasingLinearCubicBezier)
        ));
        Arc::new(spec)
    }

    /// The progress's color: the scheme's primary (Compose's `indicatorColor`).
    pub fn indicator_color() -> Color {
        ProgressIndicatorTokens::ActiveIndicatorColor.value()
    }

    /// The track's color: the scheme's secondary container (Compose's `trackColor`).
    pub fn track_color() -> Color {
        ProgressIndicatorTokens::TrackColor.value()
    }

    /// A linear indicator's progress stroke: 4 dp, round (Compose's `linearIndicatorStroke`).
    pub fn linear_indicator_stroke() -> Stroke {
        round_stroke(LinearProgressIndicatorTokens::ActiveThickness)
    }

    /// A circular indicator's progress stroke: 4 dp, round (Compose's `circularIndicatorStroke`).
    pub fn circular_indicator_stroke() -> Stroke {
        round_stroke(CircularProgressIndicatorTokens::ActiveThickness)
    }

    /// A linear indicator's track stroke: 4 dp, round (Compose's `linearTrackStroke`).
    pub fn linear_track_stroke() -> Stroke {
        round_stroke(LinearProgressIndicatorTokens::TrackThickness)
    }

    /// A circular indicator's track stroke: 4 dp, round (Compose's `circularTrackStroke`).
    pub fn circular_track_stroke() -> Stroke {
        round_stroke(CircularProgressIndicatorTokens::TrackThickness)
    }

    /// A determinate linear indicator's wavelength: 40 dp.
    pub const LinearDeterminateWavelength: Dp = LinearProgressIndicatorTokens::ActiveWaveWavelength;

    /// An indeterminate linear indicator's wavelength: 20 dp.
    pub const LinearIndeterminateWavelength: Dp = LinearProgressIndicatorTokens::IndeterminateActiveWaveWavelength;

    /// A linear indicator's height: 10 dp.
    pub const LinearContainerHeight: Dp = LinearProgressIndicatorTokens::WaveHeight;

    /// A linear indicator's width: 240 dp.
    pub const LinearContainerWidth: Dp = Dp(240.0);

    /// A linear indicator's stop indicator size: 4 dp.
    pub const LinearTrackStopIndicatorSize: Dp = LinearProgressIndicatorTokens::StopSize;

    /// A circular indicator's size: 48 dp.
    pub const CircularContainerSize: Dp = CircularProgressIndicatorTokens::WaveSize;

    /// A circular indicator's wavelength: 15 dp.
    pub const CircularWavelength: Dp = CircularProgressIndicatorTokens::ActiveWaveWavelength;

    /// The gap between a linear indicator's progress and its track: 4 dp.
    pub const LinearIndicatorTrackGapSize: Dp = LinearProgressIndicatorTokens::TrackActiveSpace;

    /// The gap between a circular indicator's progress and its track: 4 dp.
    pub const CircularIndicatorTrackGapSize: Dp = CircularProgressIndicatorTokens::TrackActiveSpace;

    /// The amplitude of a progress (Compose's `indicatorAmplitude`): the most from past 10% of the progress to
    /// short of 95%, else none. One function (Kotlin's one lambda instance: an element given it is the same).
    pub fn indicator_amplitude() -> AmplitudeFunction {
        kompoz_runtime::tls::thread_local! {
            static INDICATOR_AMPLITUDE: AmplitudeFunction = Rc::new(|progress: f32| {
                // Sets the amplitude to the max on 10%, and back to zero on 95% of the progress.
                if progress <= 0.1 || progress >= 0.95 { 0.0 } else { 1.0 }
            });
        }
        INDICATOR_AMPLITUDE.with(Rc::clone)
    }
}

/// Compose's `Stroke(width = with(LocalDensity.current) { thickness.toPx() }, cap = StrokeCap.Round)`.
fn round_stroke(thickness: Dp) -> Stroke {
    Stroke::new(
        LocalDensity.current().to_px(thickness),
        Stroke::DefaultMiter,
        StrokeCap::Round,
        StrokeJoin::Miter,
        None,
    )
}

/// Compose's internal `IncreasingAmplitudeAnimationSpec`: an amplitude rising, 500 ms on the standard curve.
pub(crate) fn IncreasingAmplitudeAnimationSpec() -> TweenSpec<f32> {
    named_args!(tween(
        duration_millis = MotionTokens::DurationLong2 as i32,
        easing = Arc::new(MotionTokens::EasingStandardCubicBezier)
    ))
}

/// Compose's internal `DecreasingAmplitudeAnimationSpec`: an amplitude falling, 500 ms on the emphasized
/// accelerating curve.
pub(crate) fn DecreasingAmplitudeAnimationSpec() -> TweenSpec<f32> {
    named_args!(tween(
        duration_millis = MotionTokens::DurationLong2 as i32,
        easing = Arc::new(MotionTokens::EasingEmphasizedAccelerateCubicBezier)
    ))
}

/// Advances `clock` by one unit a millisecond, calling `on_frame` on every frame, until `is_indeterminate` returns
/// false (Compose's internal `AnimationState<Float, AnimationVector1D>.animateIndeterminateCycle`). The clock
/// follows the [`MotionDurationScale`] (an infinite repeat of one cycle from where it is: its value goes round). Its
/// value modulo `cycle_duration_millis` is the play time in the
/// indeterminate cycle: the indicators' nodes draw their indeterminate lines at that time of their specs, and pick
/// up from where they are when the progress becomes known.
pub(crate) async fn animate_indeterminate_cycle(
    clock: &AnimationState<f32, AnimationVector1D>,
    cycle_duration_millis: i32,
    is_indeterminate: Rc<dyn Fn() -> bool>,
    on_frame: Rc<dyn Fn(&AnimationScope<f32, AnimationVector1D>)>,
) {
    let mut sequential_animation = true;
    while is_indeterminate() {
        let (state, indeterminate, frame) = (clock.clone(), is_indeterminate.clone(), on_frame.clone());
        // (Kotlin's try/catch of a CancellationException: `catch_cancellation` gives the cancellation from inside,
        // the coroutine itself cancelled ends this as Kotlin's ensureActive() would)
        let cycle = catch_cancellation(move |_| async move {
            let animation: TweenSpec<f32> =
                named_args!(tween(duration_millis = cycle_duration_millis, easing = Arc::new(LinearEasing)));
            let spec: Arc<dyn AnimationSpec<f32>> = Arc::new(named_args!(infinite_repeatable(animation)));
            let target_value = state.peek() + cycle_duration_millis as f32;
            named_args!(state.animate_to(
                target_value,
                animation_spec = spec,
                sequential_animation = sequential_animation,
                block = Box::new(move |scope: &AnimationScope<f32, AnimationVector1D>| {
                    frame(scope);
                    if !indeterminate() {
                        scope.cancel_animation();
                    }
                })
            ))
            .await;
        })
        .await;
        // An InfiniteAnimationPolicy, such as the one in tests, stops infinite animations
        // without cancelling the coroutine.
        let stopped_by_policy = cycle.is_err();
        // An infinite animation also ends when animations are disabled.
        let motion_duration_scale = current_coroutine_context().get::<MotionDurationScale>();
        let indeterminate = is_indeterminate.clone();
        snapshot_flow(move || {
            !indeterminate()
                || (!stopped_by_policy && motion_duration_scale.as_ref().map_or(1.0, |s| s.scale_factor()) > 0.0)
        })
        .filter(|done| *done)
        .take(1)
        .collect(|_| {})
        .await;
        sequential_animation = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_animation::float_animation_state;
    use kompoz_coroutines::{LaunchedEffect, LocalEffectCoroutineContext, current_effect_coroutine_context};
    use kompoz_runtime::{KompozitionLocalProvider, kompozable_lambda, mutable_state_of};
    use kompoz_test::KompozTestRule;
    use std::cell::Cell;

    #[test]
    fn the_indeterminate_cycle_follows_the_motion_duration_scale() {
        // (on the tests' one UI thread: libtest runs the tests on threads side by side)
        kompoz_test::on_the_ui_thread(|| {
            // A unit a millisecond while indeterminate; with animations off (a scale of 0) the cycle's infinite
            // animation ends at once and the clock waits for them to be on again; it returns once not indeterminate.
            let scale = mutable_state_of(1.0f32);
            let indeterminate = mutable_state_of(true);
            let clock = named_args!(float_animation_state(0.0));
            let (frames, done) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(false)));
            let (sc, ind, c, f, d) =
                (scale.clone(), indeterminate.clone(), clock.clone(), frames.clone(), done.clone());
            let rule = KompozTestRule::empty();
            rule.main_clock().set_auto_advance(false);
            rule.set_content(kompozable_lambda!(move || {
                let sc = sc.clone();
                let context =
                    current_effect_coroutine_context().plus_element(MotionDurationScale::from_fn(move || sc.get()));
                let (ind, c, f, d) = (ind.clone(), c.clone(), f.clone(), d.clone());
                KompozitionLocalProvider(&[LocalEffectCoroutineContext.provides_unequal(context)], move || {
                    let (ind, c, f, d) = (ind.clone(), c.clone(), f.clone(), d.clone());
                    LaunchedEffect((), async move {
                        animate_indeterminate_cycle(
                            &c,
                            1000,
                            Rc::new(move || ind.get()),
                            Rc::new(move |_: &AnimationScope<f32, AnimationVector1D>| f.set(f.get() + 1)),
                        )
                        .await;
                        d.set(true);
                    });
                });
            }));
            rule.main_clock().advance_time_by(1500); // (on, past a whole cycle: the clock repeats it, from 0 to 1000)
            let on = clock.peek();
            assert!(on > 400.0 && on <= 500.0, "{on}");

            scale.set(0.0);
            rule.main_clock().advance_time_by(100);
            let off = clock.peek();
            let frames_off = frames.get();
            rule.main_clock().advance_time_by(500);
            assert!(clock.peek() == off && frames.get() == frames_off && !done.get(), "{off} {}", clock.peek());

            scale.set(1.0);
            rule.main_clock().advance_time_by(300);
            let again = clock.peek() - off;
            assert!(again > 200.0 && again <= 300.0, "{again}");

            indeterminate.set(false);
            rule.main_clock().advance_time_by(50);
            assert!(done.get());
            let end = clock.peek();
            rule.main_clock().advance_time_by(100);
            assert_eq!(clock.peek(), end);
        });
    }
}
