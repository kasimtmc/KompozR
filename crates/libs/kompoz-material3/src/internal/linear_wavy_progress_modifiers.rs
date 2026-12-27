//! The drawing of the linear wavy progress indicators, as Compose's internal LinearWavyProgressModifiers.kt
//! (material3 1.6): the modifier ([`LinearWavyProgressModifiers`]) whose node draws the track, the progress lines (a
//! wave of the amplitude asked, moving along at its speed) and the stop indicator; the amplitude animated as it
//! changes; while the progress is not finite, the two indeterminate lines run by the node's own clock (handing off
//! to the progress once it is known); the paths cached (a full wave measured once, the parts to draw cut from it
//! with a [`PathMeasure`]).
//!
//! Translated from Jetpack Compose's `androidx/compose/material3/internal/LinearWavyProgressModifiers.kt` (Copyright
//! 2025 The Android Open Source Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see
//! NOTICE).

use crate::progress_indicator::{
    FirstLineTailDelay, FirstLineTailDuration, LinearAnimationDuration, SecondLineHeadDelay, fast_coerce_in,
    linear_indeterminate_first_line_head_animation_spec, linear_indeterminate_first_line_tail_animation_spec,
    linear_indeterminate_second_line_head_animation_spec, linear_indeterminate_second_line_tail_animation_spec,
};
use crate::wavy_progress_indicator::{
    DecreasingAmplitudeAnimationSpec, IncreasingAmplitudeAnimationSpec, WavyProgressIndicatorDefaults,
    animate_indeterminate_cycle,
};
use kompoz_animation::{
    Animatable, AnimationScope, AnimationSpec, AnimationVector1D, InfiniteRepeatableSpec, LinearEasing, RepeatMode,
    StartOffset, TweenSpec, VectorConverter, VectorizedAnimationSpec, float_animation_state, tween,
};
use kompoz_coroutines::Job;
use kompoz_graphics::{
    Color, Dp, DrawStyle, LayoutDirection, Matrix, Offset, Path, PathMeasure, Size, Stroke, StrokeCap,
};
use kompoz_runtime::{MutableState, mutable_float_state_of, named_args};
use kompoz_ui::draw::{CacheDrawModifierNode, CacheDrawScope, DrawScope};
use kompoz_ui::modifier::DelegatedNode;
use kompoz_ui::{Modifier, ModifierNode, ModifierNodeElement, NodeCx, NodeHandle, node_capabilities};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// The linear wavy progress modifier (Compose's internal `Modifier.linearWavyProgressIndicator`).
#[allow(clippy::too_many_arguments)]
pub(crate) trait LinearWavyProgressModifiers {
    /// Draws a linear wavy progress indicator (Compose's `linearWavyProgressIndicator`): `progress()` of the way
    /// (kept in 0..1) in `color` (`stroke`), a wave of `amplitude(progress)` (0..1 of the most the height allows)
    /// `wavelength` long moving `wave_speed` a second, its `track_color` track (`track_stroke`) `gap_size` away, a
    /// stop indicator of at most `stop_size` at its end. While `progress()` is not finite, two indeterminate lines
    /// with waves `indeterminate_wavelength` long moving `indeterminate_wave_speed` a second (Kotlin's defaults:
    /// [`WavyProgressIndicatorDefaults::LinearIndeterminateWavelength`], a wavelength a second), `amplitude` given
    /// NaN.
    fn linear_wavy_progress_indicator(
        self,
        progress: Rc<dyn Fn() -> f32>,
        color: Color,
        track_color: Color,
        stroke: Stroke,
        track_stroke: Stroke,
        gap_size: Dp,
        stop_size: Dp,
        amplitude: Rc<dyn Fn(f32) -> f32>,
        wavelength: Dp,
        wave_speed: Dp,
        indeterminate_wavelength: Dp,
        indeterminate_wave_speed: Dp,
    ) -> Modifier;
}

impl LinearWavyProgressModifiers for Modifier {
    fn linear_wavy_progress_indicator(
        self,
        progress: Rc<dyn Fn() -> f32>,
        color: Color,
        track_color: Color,
        stroke: Stroke,
        track_stroke: Stroke,
        gap_size: Dp,
        stop_size: Dp,
        amplitude: Rc<dyn Fn(f32) -> f32>,
        wavelength: Dp,
        wave_speed: Dp,
        indeterminate_wavelength: Dp,
        indeterminate_wave_speed: Dp,
    ) -> Modifier {
        self.then(Modifier::element(LinearWavyProgressElement {
            progress,
            amplitude,
            color,
            track_color,
            stroke,
            track_stroke,
            gap_size,
            stop_size,
            wavelength,
            wave_speed,
            indeterminate_wavelength,
            indeterminate_wave_speed,
        }))
    }
}

// ---- The element ------------------------------------------------------------------------------------------------

/// Compose's private `LinearWavyProgressElement`: equal by its parameters, the lambdas by identity.
struct LinearWavyProgressElement {
    progress: Rc<dyn Fn() -> f32>,
    amplitude: Rc<dyn Fn(f32) -> f32>,
    color: Color,
    track_color: Color,
    stroke: Stroke,
    track_stroke: Stroke,
    gap_size: Dp,
    stop_size: Dp,
    wavelength: Dp,
    wave_speed: Dp,
    indeterminate_wavelength: Dp,
    indeterminate_wave_speed: Dp,
}

impl PartialEq for LinearWavyProgressElement {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.progress, &other.progress)
            && Rc::ptr_eq(&self.amplitude, &other.amplitude)
            && self.color == other.color
            && self.track_color == other.track_color
            && self.stroke == other.stroke
            && self.track_stroke == other.track_stroke
            && self.gap_size == other.gap_size
            && self.stop_size == other.stop_size
            && self.wavelength == other.wavelength
            && self.wave_speed == other.wave_speed
            && self.indeterminate_wavelength == other.indeterminate_wavelength
            && self.indeterminate_wave_speed == other.indeterminate_wave_speed
    }
}

impl ModifierNodeElement for LinearWavyProgressElement {
    type Node = LinearWavyProgressNode;

    fn create(&self) -> LinearWavyProgressNode {
        let vectorize = |spec: InfiniteRepeatableSpec<f32>| spec.vectorize(&f32::VectorConverter);
        LinearWavyProgressNode(Rc::new(LinearWavyProgress {
            progress: RefCell::new(self.progress.clone()),
            amplitude: RefCell::new(self.amplitude.clone()),
            color: Cell::new(self.color),
            track_color: Cell::new(self.track_color),
            stroke: RefCell::new(self.stroke.clone()),
            track_stroke: RefCell::new(self.track_stroke.clone()),
            gap_size: Cell::new(self.gap_size),
            stop_size: Cell::new(self.stop_size),
            wavelength: Cell::new(self.wavelength),
            wave_speed: Cell::new(self.wave_speed),
            indeterminate_wavelength: Cell::new(self.indeterminate_wavelength),
            indeterminate_wave_speed: Cell::new(self.indeterminate_wave_speed),
            indeterminate: Cell::new(false),
            indeterminate_job: RefCell::new(None),
            cycle_play_time_millis: Cell::new(0.0),
            draw_second_line: Cell::new(true),
            handoff_fraction: Cell::new(1.0),
            wave_offset: mutable_float_state_of(0.0),
            offset_animation_job: RefCell::new(None),
            amplitude_animatable: RefCell::new(None),
            amplitude_animation_job: RefCell::new(None),
            current_target_amplitude: Cell::new(-1.0),
            progress_drawing_cache: RefCell::new(LinearProgressDrawingCache::new()),
            first_line_head: vectorize(linear_indeterminate_first_line_head_animation_spec()),
            first_line_tail: vectorize(linear_indeterminate_first_line_tail_animation_spec()),
            second_line_head: vectorize(linear_indeterminate_second_line_head_animation_spec()),
            second_line_tail: vectorize(linear_indeterminate_second_line_tail_animation_spec()),
            handle: RefCell::new(None),
            cache_draw_node: RefCell::new(None),
        }))
    }

    fn update(&self, node: &mut LinearWavyProgressNode) {
        let node = &node.0;
        node.set_color(self.color);
        node.set_track_color(self.track_color);
        node.set_stroke(self.stroke.clone());
        node.set_track_stroke(self.track_stroke.clone());
        node.set_gap_size(self.gap_size);
        node.set_stop_size(self.stop_size);
        node.set_wavelength(self.wavelength);
        node.set_wave_speed(self.wave_speed);
        node.set_indeterminate_wavelength(self.indeterminate_wavelength);
        node.set_indeterminate_wave_speed(self.indeterminate_wave_speed);
        let changed = !Rc::ptr_eq(&node.progress.borrow(), &self.progress)
            || !Rc::ptr_eq(&node.amplitude.borrow(), &self.amplitude);
        if changed {
            *node.progress.borrow_mut() = self.progress.clone();
            *node.amplitude.borrow_mut() = self.amplitude.clone();
            node.invalidate_draw_cache();
        }
    }

    fn name(&self) -> &'static str {
        "linearWavyProgressIndicator"
    }
}

// ---- The node ---------------------------------------------------------------------------------------------------

/// Compose's private `LinearWavyProgressNode` (a DelegatingNode): what it holds is shared with its draw cache node
/// and its coroutines, so it lives behind an `Rc`; the draw cache is delegated to as the node is first attached (a
/// node has its context then) and holds it weakly (the node holds the delegate).
struct LinearWavyProgressNode(Rc<LinearWavyProgress>);

/// The node's parameters and state: a change of color drawn again, of a size the cache built again, of the active
/// wave the offset animation started again; the indeterminate cycle's play time and the handoff to the progress; the
/// wave offset and amplitude animations; the drawing cache; the indeterminate lines' specs on vectors (read at the
/// cycle's play time).
struct LinearWavyProgress {
    progress: RefCell<Rc<dyn Fn() -> f32>>,
    amplitude: RefCell<Rc<dyn Fn(f32) -> f32>>,
    color: Cell<Color>,
    track_color: Cell<Color>,
    stroke: RefCell<Stroke>,
    track_stroke: RefCell<Stroke>,
    gap_size: Cell<Dp>,
    stop_size: Cell<Dp>,
    wavelength: Cell<Dp>,
    wave_speed: Cell<Dp>,
    indeterminate_wavelength: Cell<Dp>,
    indeterminate_wave_speed: Cell<Dp>,

    indeterminate: Cell<bool>,
    indeterminate_job: RefCell<Option<Job>>,
    cycle_play_time_millis: Cell<f32>,
    draw_second_line: Cell<bool>,
    handoff_fraction: Cell<f32>,

    wave_offset: MutableState<f32>,
    offset_animation_job: RefCell<Option<Job>>,

    amplitude_animatable: RefCell<Option<Animatable<f32, AnimationVector1D>>>,
    amplitude_animation_job: RefCell<Option<Job>>,
    current_target_amplitude: Cell<f32>,

    progress_drawing_cache: RefCell<LinearProgressDrawingCache>,
    first_line_head: Box<dyn VectorizedAnimationSpec<AnimationVector1D>>,
    first_line_tail: Box<dyn VectorizedAnimationSpec<AnimationVector1D>>,
    second_line_head: Box<dyn VectorizedAnimationSpec<AnimationVector1D>>,
    second_line_tail: Box<dyn VectorizedAnimationSpec<AnimationVector1D>>,

    handle: RefCell<Option<NodeHandle>>,
    cache_draw_node: RefCell<Option<DelegatedNode<CacheDrawModifierNode>>>,
}

impl LinearWavyProgress {
    fn set_color(&self, value: Color) {
        if self.color.get() != value {
            self.color.set(value);
            self.invalidate_draw();
        }
    }

    fn set_track_color(&self, value: Color) {
        if self.track_color.get() != value {
            self.track_color.set(value);
            self.invalidate_draw();
        }
    }

    fn set_stroke(&self, value: Stroke) {
        if *self.stroke.borrow() != value {
            *self.stroke.borrow_mut() = value;
            self.invalidate_draw_cache();
        }
    }

    fn set_track_stroke(&self, value: Stroke) {
        if *self.track_stroke.borrow() != value {
            *self.track_stroke.borrow_mut() = value;
            self.invalidate_draw_cache();
        }
    }

    fn set_gap_size(&self, value: Dp) {
        if self.gap_size.get() != value {
            self.gap_size.set(value);
            self.invalidate_draw_cache();
        }
    }

    fn set_stop_size(&self, value: Dp) {
        if self.stop_size.get() != value {
            self.stop_size.set(value);
            self.invalidate_draw();
        }
    }

    fn set_wavelength(self: &Rc<Self>, value: Dp) {
        if self.wavelength.get() != value {
            self.wavelength.set(value);
            if !self.indeterminate.get() {
                self.update_offset_animation(); // Restart animation
            }
            self.invalidate_draw_cache();
        }
    }

    fn set_wave_speed(self: &Rc<Self>, value: Dp) {
        if self.wave_speed.get() != value {
            self.wave_speed.set(value);
            if !self.indeterminate.get() {
                self.update_offset_animation(); // Restart animation
            }
            self.invalidate_draw_cache();
        }
    }

    fn set_indeterminate_wavelength(self: &Rc<Self>, value: Dp) {
        if self.indeterminate_wavelength.get() != value {
            self.indeterminate_wavelength.set(value);
            if self.indeterminate.get() {
                self.update_offset_animation(); // Restart animation
            }
            self.invalidate_draw_cache();
        }
    }

    fn set_indeterminate_wave_speed(self: &Rc<Self>, value: Dp) {
        if self.indeterminate_wave_speed.get() != value {
            self.indeterminate_wave_speed.set(value);
            if self.indeterminate.get() {
                self.update_offset_animation(); // Restart animation
            }
            self.invalidate_draw_cache();
        }
    }

    /// The wavelength now (Compose's `activeWavelength`): the indeterminate one while indeterminate.
    fn active_wavelength(&self) -> Dp {
        if self.indeterminate.get() { self.indeterminate_wavelength.get() } else { self.wavelength.get() }
    }

    /// The wave speed now (Compose's `activeWaveSpeed`).
    fn active_wave_speed(&self) -> Dp {
        if self.indeterminate.get() { self.indeterminate_wave_speed.get() } else { self.wave_speed.get() }
    }

    fn progress(&self) -> f32 {
        let progress = self.progress.borrow().clone();
        progress()
    }

    fn is_attached(&self) -> bool {
        self.handle.borrow().as_ref().is_some_and(NodeHandle::is_attached)
    }

    fn coroutine_scope(&self) -> Option<kompoz_coroutines::CoroutineScope> {
        self.handle.borrow().as_ref().and_then(NodeHandle::coroutine_scope)
    }

    /// Compose's `onAttach`: the indeterminate animation started for a progress that is not finite, else
    /// potentially the wave offset animation; the draw cache built again (it outlives a detach, so it restarts what
    /// `on_detach` reset).
    fn on_attach(self: &Rc<Self>) {
        if !self.progress().is_finite() {
            self.start_indeterminate_animation();
        } else {
            // Potentially start the wave offset animation.
            self.update_offset_animation();
        }
        // The draw cache outlives a detach, so rebuild it to restart what onDetach() reset.
        self.invalidate_draw_cache();
    }

    /// Compose's `onDetach` (the coroutines end with the node's scope).
    fn on_detach(&self) {
        *self.amplitude_animatable.borrow_mut() = None;
        self.current_target_amplitude.set(-1.0);
        *self.indeterminate_job.borrow_mut() = None;
        self.indeterminate.set(false);
        self.handoff_fraction.set(1.0);
    }

    /// Draws again (Compose's `cacheDrawNode.invalidateDraw()`).
    fn invalidate_draw(&self) {
        if let Some(h) = self.handle.borrow().as_ref() {
            h.invalidate_draw();
        }
    }

    /// Builds the cache again as it is next drawn (Compose's `invalidateDrawCache`: the cache node's).
    fn invalidate_draw_cache(&self) {
        let cache = self.cache_draw_node.borrow().clone();
        if let Some(cache) = cache {
            cache.borrow_mut().invalidate_draw_cache();
        }
    }

    /// Updates the wave offset animation, potentially starting it if it is not already running (Compose's
    /// `updateOffsetAnimation`): a wave length every `wavelength / wave_speed` seconds of the active wave (at least
    /// 50 ms) from where it is, forever; none (the offset 0) without a speed or a wavelength.
    fn update_offset_animation(&self) {
        if let Some(job) = self.offset_animation_job.borrow_mut().take() {
            job.cancel();
        }

        if !self.is_attached() {
            return;
        }

        let (current_wavelength, current_wave_speed) = (self.active_wavelength(), self.active_wave_speed());
        if current_wave_speed > Dp(0.0) && current_wavelength > Dp(0.0) {
            let duration_millis =
                fast_round_to_int((current_wavelength.0 / current_wave_speed.0) * 1000.0).max(MinAnimationDuration);
            let Some(scope) = self.coroutine_scope() else { return };
            let wave_offset = self.wave_offset.clone();
            let job = named_args!(scope.launch(async move {
                // Start from current offset
                let start_value = wave_offset.peek();
                let offset_animatable = Animatable(start_value);
                let end_value = start_value + 1.0;
                named_args!(offset_animatable.update_bounds(Some(start_value), Some(end_value)));
                let animation: TweenSpec<f32> =
                    named_args!(tween(duration_millis = duration_millis, easing = Arc::new(LinearEasing)));
                let spec: Arc<dyn AnimationSpec<f32>> =
                    Arc::new(InfiniteRepeatableSpec::new(animation, RepeatMode::Restart, StartOffset::default()));
                let offset = wave_offset.clone();
                named_args!(offset_animatable.animate_to(
                    end_value,
                    animation_spec = spec,
                    block = on_frame_of(move |a: &Animatable<f32, AnimationVector1D>| { offset.set(a.value() % 1.0) })
                ))
                .await;
            }));
            *self.offset_animation_job.borrow_mut() = Some(job);
        } else {
            // No speed or wavelength, so we ensure that the offset is snapped to 0
            self.wave_offset.set(0.0);
        }
    }

    /// Updates an amplitude change animation (Compose's `updateAmplitudeAnimation`): made at the target the first
    /// time; a new target animated to at once (the running animation cancelled), rising on the standard curve,
    /// falling on the emphasized accelerating one.
    fn update_amplitude_animation(&self, target_amplitude: f32) {
        let current_amplitude_animatable = self
            .amplitude_animatable
            .borrow_mut()
            .get_or_insert_with(|| {
                self.current_target_amplitude.set(target_amplitude);
                Animatable(target_amplitude)
            })
            .clone();

        if self.is_attached() && self.current_target_amplitude.get() != target_amplitude {
            self.current_target_amplitude.set(target_amplitude);
            if let Some(job) = self.amplitude_animation_job.borrow_mut().take() {
                job.cancel();
            }
            let Some(scope) = self.coroutine_scope() else { return };
            let job = named_args!(scope.launch(async move {
                let spec: Arc<dyn AnimationSpec<f32>> = if current_amplitude_animatable.peek() < target_amplitude {
                    Arc::new(IncreasingAmplitudeAnimationSpec())
                } else {
                    Arc::new(DecreasingAmplitudeAnimationSpec())
                };
                named_args!(current_amplitude_animatable.animate_to(target_amplitude, animation_spec = spec)).await;
            }));
            *self.amplitude_animation_job.borrow_mut() = Some(job);
        }
    }

    /// Compose's `determinateProgress`: the progress kept in 0..1, 0 while it is not finite.
    fn determinate_progress(&self) -> f32 {
        let current_progress = self.progress();
        if !current_progress.is_finite() { 0.0 } else { fast_coerce_in(current_progress, 0.0, 1.0) }
    }

    /// Compose's `targetAmplitude`: the amplitude of the progress (of NaN while indeterminate) kept in 0..1, the
    /// most for NaN.
    fn target_amplitude(&self) -> f32 {
        let amplitude = self.amplitude.borrow().clone();
        let value = amplitude(if self.indeterminate.get() { f32::NAN } else { self.determinate_progress() });
        if value.is_nan() { 1.0 } else { fast_coerce_in(value, 0.0, 1.0) }
    }

    /// Starts the indeterminate animation (Compose's `startIndeterminateAnimation`): the indeterminate wave's
    /// offset animation and a clock running the lines' cycle while the progress is not finite. Once it is, the lines
    /// finish leaving the track — the second one only if it had entered —, playing faster up to 2.5 times; if the
    /// progress turned indeterminate again meanwhile, the cycle goes on. Then the determinate wave (its amplitude
    /// snapped to the progress's), and the progress and the stop indicator grown from nothing to theirs.
    fn start_indeterminate_animation(self: &Rc<Self>) {
        self.indeterminate.set(true);
        self.cycle_play_time_millis.set(0.0);
        self.draw_second_line.set(true);
        self.handoff_fraction.set(1.0);
        self.update_offset_animation();
        if let Some(job) = self.indeterminate_job.borrow_mut().take() {
            job.cancel();
        }
        let Some(scope) = self.coroutine_scope() else { return };
        let this = self.clone();
        let job = named_args!(scope.launch(async move {
            let clock = named_args!(float_animation_state(0.0));
            let node = this.clone();
            let on_frame: Rc<dyn Fn(&AnimationScope<f32, AnimationVector1D>)> = Rc::new(move |scope| {
                let play_time_millis = scope.value() % LinearAnimationDuration as f32;
                if play_time_millis < node.cycle_play_time_millis.get() {
                    node.draw_second_line.set(true);
                }
                node.cycle_play_time_millis.set(play_time_millis);
                node.invalidate_draw();
            });
            let node = this.clone();
            let is_indeterminate: Rc<dyn Fn() -> bool> = Rc::new(move || !node.progress().is_finite());
            loop {
                animate_indeterminate_cycle(
                    &clock,
                    LinearAnimationDuration,
                    is_indeterminate.clone(),
                    on_frame.clone(),
                )
                .await;
                let cycle_play_time_millis = this.cycle_play_time_millis.get();
                this.draw_second_line
                    .set(this.draw_second_line.get() && cycle_play_time_millis > SecondLineHeadDelay as f32);
                let exit_distance_millis =
                    (if this.draw_second_line.get() { LinearAnimationDuration } else { FirstLineExitMillis }) as f32
                        - cycle_play_time_millis;
                if exit_distance_millis > 0.0 {
                    let (frame, indeterminate) = (on_frame.clone(), is_indeterminate.clone());
                    named_args!(clock.animate_to(
                        clock.peek() + exit_distance_millis,
                        animation_spec = handoff_exit_animation_spec(exit_distance_millis),
                        sequential_animation = true,
                        block = Box::new(move |scope: &AnimationScope<f32, AnimationVector1D>| {
                            frame(scope);
                            if indeterminate() {
                                scope.cancel_animation();
                            }
                        })
                    ))
                    .await;
                }
                if !is_indeterminate() {
                    break;
                }
            }

            this.indeterminate.set(false);
            this.cycle_play_time_millis.set(0.0);
            this.handoff_fraction.set(0.0);
            let determinate_amplitude = this.target_amplitude();
            this.current_target_amplitude.set(determinate_amplitude);
            if let Some(job) = this.amplitude_animation_job.borrow_mut().take() {
                job.cancel();
            }
            let amplitude_animatable = this.amplitude_animatable.borrow().clone();
            if let Some(animatable) = amplitude_animatable {
                animatable.snap_to(determinate_amplitude).await;
            }
            this.update_offset_animation();
            this.invalidate_draw_cache();
            let node = this.clone();
            named_args!(Animatable(0.0f32).animate_to(
                1.0,
                animation_spec = Arc::new(WavyProgressIndicatorDefaults::ProgressAnimationSpec()),
                block = on_frame_of(move |a: &Animatable<f32, AnimationVector1D>| {
                    node.handoff_fraction.set(a.value());
                    node.invalidate_draw();
                })
            ))
            .await;
        }));
        *self.indeterminate_job.borrow_mut() = Some(job);
    }

    /// The fractions to draw (Compose's `progressFractions`): each indeterminate line's tail and head at the
    /// cycle's play time (the second line none once it was left out of the handoff), else from 0 to the progress
    /// times the handoff. (Kotlin's two arrays reused: here one array on the stack and how much of it counts.)
    fn progress_fractions(&self) -> ([f32; 4], usize) {
        if self.indeterminate.get() {
            let t = self.cycle_play_time_millis.get();
            let second = self.draw_second_line.get();
            let fractions = [
                value_at(&*self.first_line_tail, t),
                value_at(&*self.first_line_head, t),
                if second { value_at(&*self.second_line_tail, t) } else { 0.0 },
                if second { value_at(&*self.second_line_head, t) } else { 0.0 },
            ];
            (fractions, 4)
        } else {
            // Start is always 0f for determinate
            ([0.0, self.determinate_progress() * self.handoff_fraction.get(), 0.0, 0.0], 2)
        }
    }

    /// Compose's `cacheDrawNode`'s block: a progress turned indeterminate starts the indeterminate animation; the
    /// amplitude's target animated to; then each frame the paths brought up to date and drawn.
    fn build_draw_cache(self: &Rc<Self>, scope: &mut CacheDrawScope) -> kompoz_ui::draw::DrawResult {
        let current_progress = self.progress();
        if !current_progress.is_finite() && !self.indeterminate.get() {
            self.start_indeterminate_animation();
        }

        // In case the amplitude was updated, update the animation that will transition it
        // smoothly.
        self.update_amplitude_animation(self.target_amplitude());

        let this = self.clone();
        scope.on_draw_with_content(move |c| {
            // Read from the states here and update the LinearProgressDrawingCache inside
            // the onDrawWithContent to avoid voiding the cache at this
            // CacheDrawModifierNode.
            let current_amplitude = this.amplitude_animatable.borrow().as_ref().map_or(0.0, |a| a.value());
            let (fractions, count) = this.progress_fractions();
            let fractions = &fractions[..count];
            let (stroke, track_stroke) = (this.stroke.borrow().clone(), this.track_stroke.borrow().clone());
            let size = c.size();
            let wavelength_px = c.to_px(this.active_wavelength());
            let gap_size_px = c.to_px(this.gap_size.get());
            let mut cache = this.progress_drawing_cache.borrow_mut();
            cache.update_paths(
                size,
                wavelength_px,
                fractions,
                current_amplitude,
                if current_amplitude > 0.0 { this.wave_offset.value() } else { 0.0 },
                gap_size_px,
                &stroke,
                &track_stroke,
            );

            // Draw
            let (color, track_color) = (this.color.get(), this.track_color.get());
            let indeterminate = this.indeterminate.get();
            let stop_size = this.stop_size.get() * this.handoff_fraction.get();
            let degrees = if c.layout_direction() == LayoutDirection::Ltr { 0.0 } else { 180.0 };
            let pivot = c.center();
            c.rotate_with(degrees, pivot, |c| {
                // Draw track
                named_args!(c.draw_path(
                    &cache.track_path_to_draw,
                    track_color,
                    style = DrawStyle::Stroke(track_stroke.clone())
                ));

                // Draw the progress
                if let Some(progress_paths) = &cache.progress_paths_to_draw {
                    for path in progress_paths {
                        named_args!(c.draw_path(path, color, style = DrawStyle::Stroke(stroke.clone())));
                    }
                }

                // Draw a stop indicator
                if !indeterminate {
                    draw_stop_indicator(
                        c,
                        fractions[1],
                        size,
                        stop_size,
                        cache.current_stroke_cap_width,
                        &track_stroke,
                        color,
                    );
                }
            });
        })
    }
}

impl ModifierNode for LinearWavyProgressNode {
    node_capabilities!();

    fn on_attach(&mut self, cx: &NodeCx) {
        let node = &self.0;
        *node.handle.borrow_mut() = Some(cx.handle());
        if node.cache_draw_node.borrow().is_none() {
            // (weakly: the node holds its delegate)
            let weak: Weak<LinearWavyProgress> = Rc::downgrade(node);
            let delegated =
                cx.delegate(CacheDrawModifierNode(move |scope: &mut CacheDrawScope| match weak.upgrade() {
                    Some(node) => node.build_draw_cache(scope),
                    None => scope.on_draw_with_content(|_| {}),
                }));
            *node.cache_draw_node.borrow_mut() = Some(delegated);
        }
        node.on_attach();
    }

    fn on_detach(&mut self, _: &NodeCx) {
        self.0.on_detach();
    }
}

// ---- The indeterminate handoff -----------------------------------------------------------------------------------

/// Where the first line has left the track (Compose's `FirstLineExitMillis`).
const FirstLineExitMillis: i32 = FirstLineTailDelay + FirstLineTailDuration;
/// The fastest the lines play leaving the track (Compose's `HandoffMaxPlaybackSpeed`).
const HandoffMaxPlaybackSpeed: f32 = 2.5;
/// How long the playback takes to reach that speed (Compose's `HandoffPlaybackRampMillis`).
const HandoffPlaybackRampMillis: f32 = 150.0;
/// Compose's `HandoffPlaybackAcceleration`.
const HandoffPlaybackAcceleration: f32 = (HandoffMaxPlaybackSpeed - 1.0) / HandoffPlaybackRampMillis;
/// The play time the ramp covers (Compose's `HandoffPlaybackRampDistanceMillis`).
const HandoffPlaybackRampDistanceMillis: f32 = (1.0 + HandoffMaxPlaybackSpeed) / 2.0 * HandoffPlaybackRampMillis;

/// A line's fraction at `play_time_millis` of its spec (Compose's private `valueAt`). Keyframes truncate the play
/// time to whole milliseconds, so the float error is rounded away first.
fn value_at(spec: &dyn VectorizedAnimationSpec<AnimationVector1D>, play_time_millis: f32) -> f32 {
    spec.get_value_from_nanos(
        fast_round_to_int(play_time_millis) as i64 * 1_000_000,
        AnimationVector1D(0.0),
        AnimationVector1D(1.0),
        AnimationVector1D(0.0),
    )
    .value
}

/// How the lines play out `distance_millis` of their cycle as they leave the track (Compose's private
/// `handoffExitAnimationSpec`): from their speed accelerating to 2.5 times it in 150 ms, then at that.
fn handoff_exit_animation_spec(distance_millis: f32) -> Arc<dyn AnimationSpec<f32>> {
    let duration_millis = if distance_millis <= HandoffPlaybackRampDistanceMillis {
        ((1.0 + 2.0 * HandoffPlaybackAcceleration * distance_millis).sqrt() - 1.0) / HandoffPlaybackAcceleration
    } else {
        HandoffPlaybackRampMillis + (distance_millis - HandoffPlaybackRampDistanceMillis) / HandoffMaxPlaybackSpeed
    };
    let spec: TweenSpec<f32> = named_args!(tween(
        duration_millis = fast_round_to_int(duration_millis).max(1),
        easing =
            Arc::new(move |fraction: f32| handoff_exit_distance_millis(fraction * duration_millis) / distance_millis)
    ));
    Arc::new(spec)
}

/// The play time covered `time_millis` into the handoff (Compose's private `handoffExitDistanceMillis`).
fn handoff_exit_distance_millis(time_millis: f32) -> f32 {
    if time_millis <= HandoffPlaybackRampMillis {
        time_millis + HandoffPlaybackAcceleration / 2.0 * time_millis * time_millis
    } else {
        HandoffPlaybackRampDistanceMillis + HandoffMaxPlaybackSpeed * (time_millis - HandoffPlaybackRampMillis)
    }
}

// ---- The stop indicator and the drawing cache --------------------------------------------------------------------

/// Draws a stop indicator at the end of the track (Compose's private `DrawScope.drawStopIndicator`): no larger
/// than the track's stroke (a quarter of it in from the end if smaller), shrinking as the progress reaches it.
fn draw_stop_indicator(
    d: &mut DrawScope,
    progress_end: f32,
    progress_indicator_size: Size,
    max_stop_indicator_size: Dp,
    horizontal_insets: f32,
    track_stroke: &Stroke,
    color: Color,
) {
    let mut stop_indicator_size = track_stroke.width.min(d.to_px(max_stop_indicator_size));
    // This will add an additional offset to the indicator's position in case the height of the
    // progress bar is greater than the height of the indicator.
    let indicator_x_offset = if stop_indicator_size == track_stroke.width { 0.0 } else { track_stroke.width / 4.0 };

    let mut indicator_x = progress_indicator_size.width - stop_indicator_size - indicator_x_offset;
    let progress_x = progress_indicator_size.width * progress_end + horizontal_insets;
    if indicator_x <= progress_x {
        stop_indicator_size = 0f32.max(stop_indicator_size - (progress_x - indicator_x));
        indicator_x = progress_x;
    }

    if stop_indicator_size > 0.0 {
        if track_stroke.cap == StrokeCap::Round {
            named_args!(d.draw_circle(
                color,
                radius = stop_indicator_size / 2.0,
                center = Offset::new(indicator_x + stop_indicator_size / 2.0, progress_indicator_size.height / 2.0)
            ));
        } else {
            named_args!(d.draw_rect(
                color,
                top_left = Offset::new(indicator_x, (progress_indicator_size.height - stop_indicator_size) / 2.0),
                size = Size::new(stop_indicator_size, stop_indicator_size)
            ));
        }
    }
}

/// The paths a linear wavy indicator draws, made again only as what they depend on changes (Compose's private
/// `LinearProgressDrawingCache`): a full wave (or line) across the width and two wavelengths more, measured; the
/// progress parts cut from it (shifted by the offset, flattened to the amplitude); the track in the gaps.
struct LinearProgressDrawingCache {
    current_wavelength: f32,
    current_amplitude: f32,
    current_size: Size,
    current_progress_fractions: Option<Vec<f32>>,
    current_indicator_track_gap_size: f32,
    current_wave_offset: f32,
    current_stroke: Stroke,
    current_track_stroke: Stroke,

    // This scale value is used to grab segments from the pathMeasure in the correct length.
    // It holds a value that is the result of dividing the PathMeasure length by the actual Path
    // width (in pixels) that it's holding. When the amplitude is zero and the line is flat, the
    // scale would be 1.0. However, when the amplitude is greater than zero, the path is wavy and
    // its measured length in the PathMeasure would be longer than its measured width on screen, so
    // the scale would be greater than 1.0.
    progress_path_scale: f32,

    /// The full path: the whole width and a couple of waves more, at the most amplitude the height allows.
    full_progress_path: Path,
    /// What measures the full path.
    path_measure: PathMeasure,
    /// The track to draw.
    track_path_to_draw: Path,
    /// The progress parts to draw (one a pair of fractions).
    progress_paths_to_draw: Option<Vec<Path>>,
    /// The room the caps need at each end.
    current_stroke_cap_width: f32,
}

impl LinearProgressDrawingCache {
    fn new() -> LinearProgressDrawingCache {
        let current_stroke = Stroke::default();
        LinearProgressDrawingCache {
            current_wavelength: -1.0,
            current_amplitude: -1.0,
            current_size: Size::Unspecified,
            current_progress_fractions: None,
            current_indicator_track_gap_size: 0.0,
            current_wave_offset: -1.0,
            current_track_stroke: current_stroke.clone(),
            current_stroke,
            progress_path_scale: 1.0,
            full_progress_path: Path::new(),
            path_measure: PathMeasure::new(),
            track_path_to_draw: Path::new(),
            progress_paths_to_draw: None,
            current_stroke_cap_width: 0.0,
        }
    }

    /// Brings the paths up to date (Compose's `updatePaths`): the full path when the size, wavelength, strokes, gap
    /// change or the amplitude turns to or from 0, the parts to draw when the fractions, amplitude or offset do.
    #[allow(clippy::too_many_arguments)]
    fn update_paths(
        &mut self,
        size: Size,
        wavelength: f32,
        progress_fractions: &[f32],
        amplitude: f32,
        wave_offset: f32,
        gap_size: f32,
        stroke: &Stroke,
        track_stroke: &Stroke,
    ) {
        // (the indeterminate lines are two pairs, the determinate progress one: a node switching between them
        // makes the arrays again)
        let size_changed = self.current_progress_fractions.as_ref().map(Vec::len) != Some(progress_fractions.len());
        if size_changed {
            // Just create FloatArray to match the size of the given progressFractions array.
            // We will later call copyInto to copy the incoming values into this cache.
            self.current_progress_fractions = Some(vec![0.0; progress_fractions.len()]);
            self.progress_paths_to_draw = Some((0..progress_fractions.len() / 2).map(|_| Path::new()).collect());
        }
        let paths_updates = self.update_full_paths(size, wavelength, amplitude, gap_size, stroke, track_stroke);
        self.update_draw_paths(paths_updates || size_changed, progress_fractions, amplitude, wave_offset);
    }

    /// Compose's private `updateFullPaths`: whether the full path was made again.
    fn update_full_paths(
        &mut self,
        size: Size,
        wavelength: f32,
        amplitude: f32,
        gap_size: f32,
        stroke: &Stroke,
        track_stroke: &Stroke,
    ) -> bool {
        if self.current_size == size
            && self.current_wavelength == wavelength
            && self.current_stroke == *stroke
            && self.current_track_stroke == *track_stroke
            && self.current_indicator_track_gap_size == gap_size
            // Check if an amplitude change should trigger a full path update. If the amplitude
            // is turning to or from zero, this will trigger an update.
            && ((self.current_amplitude != 0.0 && amplitude != 0.0)
                || self.current_amplitude == 0.0 && amplitude == 0.0)
        {
            // No update required
            return false;
        }

        let height = size.height;
        let width = size.width;

        // Update the Stroke cap width to take into consideration when drawing the Path.
        self.current_stroke_cap_width =
            if (stroke.cap == StrokeCap::Butt && track_stroke.cap == StrokeCap::Butt) || height > width {
                0.0
            } else {
                (stroke.width / 2.0).max(track_stroke.width / 2.0)
            };

        // There are changes that should update the full path.
        let path = &mut self.full_progress_path;
        path.rewind();
        path.move_to(0.0, 0.0);

        if amplitude == 0.0 {
            // Just a line in this case, so we can optimize with a simple lineTo call.
            path.line_to(width, 0.0);
        } else {
            let half_wavelength_px = wavelength / 2.0;
            let mut anchor_x = half_wavelength_px;
            let anchor_y = 0.0;
            let mut control_x = half_wavelength_px / 2.0;

            // We set the amplitude to the max available height to create a sine-like path that will
            // later be Y-scaled on draw.
            // Note that with quadratic plotting, the height of the control point, when
            // perpendicular to the center point between the anchors, will plot a wave that peaks at
            // half the height.
            // We offset this height with the progress stroke's width to avoid cropping the drawing
            // later.
            let mut control_y = height - stroke.width;

            // Plot a path that holds a couple of extra waves. This can later be used to create a
            // progressPathToDraw with a wave offset value to simulate a wave movement.
            // Note that we add more than one wave-length to support cases where the wavelength is
            // relatively large and may end up in cases where a single extra wavelength is not
            // sufficient for the wave's motion drawing.
            let width_with_extra_phase = width + wavelength * 2.0;
            while anchor_x <= width_with_extra_phase {
                path.quadratic_to(control_x, control_y, anchor_x, anchor_y);
                anchor_x += half_wavelength_px;
                control_x += half_wavelength_px;
                control_y *= -1.0;
            }
        }

        path.translate(Offset::new(0.0, height / 2.0));

        // Update the PathMeasure with the full path
        self.path_measure.set_path(&self.full_progress_path, false);

        // Calculate the progressPathScale by dividing the length of the path that the PathMeasure
        // holds by its actual width in pixels. We will use this scale value later when grabbing
        // segments from the pathMeasure.
        let full_path_length = self.path_measure.length();
        self.progress_path_scale = full_path_length / (self.full_progress_path.get_bounds().width() + 0.000_000_01);

        // Cache the full path attributes (note that the amplitude is intentionally not cached here,
        // and will be cached on the updateDrawPaths call)
        self.current_size = size;
        self.current_wavelength = wavelength;
        self.current_stroke = stroke.clone();
        self.current_track_stroke = track_stroke.clone();
        self.current_indicator_track_gap_size = gap_size;
        true
    }

    /// Compose's private `updateDrawPaths`: the progress parts cut from the full path, shifted and flattened; the
    /// track drawn right to left in the gaps between them.
    fn update_draw_paths(&mut self, force_update: bool, progress_fractions: &[f32], amplitude: f32, wave_offset: f32) {
        assert!(!self.current_size.is_unspecified(), "updateDrawPaths was called before updateFullPaths");
        let expected = self.progress_paths_to_draw.as_ref().map_or(0, Vec::len);
        assert!(
            expected == progress_fractions.len() / 2,
            "the given progress fraction pairs do not match the expected number of progress paths to draw. \
             updateDrawPaths called with {} pairs, while there are {} expected progress paths.",
            progress_fractions.len() / 2,
            expected
        );
        if !force_update
            && self.current_progress_fractions.as_deref() == Some(progress_fractions)
            && self.current_amplitude == amplitude
            && self.current_wave_offset == wave_offset
        {
            // No update required
            return;
        }
        let width = self.current_size.width;
        let half_height = self.current_size.height / 2.0;
        let cap = self.current_stroke_cap_width;

        let mut adjusted_track_gap_size = self.current_indicator_track_gap_size;

        // The path will only be visible if the Cap can be drawn, so this flag will indicate when
        // that happens to help us adjust the gap between the active indicator and the track.
        let mut active_indicator_visible = false;

        // For each of the progress paths, apply a segment from the PathMeasure that was previously
        // created for the entire width of the progress bar. Also, draw the track parts in the gaps
        // between the progress parts.
        let mut next_end_track_offset = width - cap;
        self.track_path_to_draw.rewind();
        self.track_path_to_draw.move_to(next_end_track_offset, half_height);
        let paths = self.progress_paths_to_draw.as_mut().expect("the progress paths");
        for (i, path) in paths.iter_mut().enumerate() {
            path.rewind();

            let start_progress_fraction = progress_fractions[i * 2];
            let end_progress_fraction = progress_fractions[i * 2 + 1];

            let bar_tail = start_progress_fraction * width;
            let bar_head = end_progress_fraction * width;

            if i == 0 {
                // Potentially shorten the gap and insets when the progress bar just enters the
                // track.
                // When rounded caps are applied, we need enough space to draw the initial path
                // (i.e. circle), so by only adjusting the gap size when the
                // barHead >= currentStrokeCapWidth we ensure that the track is not being shortened
                // in this initial progress phase.
                adjusted_track_gap_size = if bar_head < cap {
                    0.0 // barHead
                } else {
                    (bar_head - cap).min(self.current_indicator_track_gap_size /*+ currentStrokeCapWidth * 2*/)
                };
                active_indicator_visible = bar_head >= cap;
            }
            // Coerce the bar's head and tail to ensure we leave room for the drawing of the
            // stroke's caps.
            let adjusted_bar_head = fast_coerce_in(bar_head, cap, width - cap);
            let adjusted_bar_tail = fast_coerce_in(bar_tail, cap, width - cap);

            // Update the progressPathToDraw
            if (end_progress_fraction - start_progress_fraction).abs() > 0.0 {
                // For flat lines (i.e. amplitude == 0), there is no need to offset the wave.
                let wave_shift = if amplitude != 0.0 { wave_offset * self.current_wavelength } else { 0.0 };
                self.path_measure.get_segment(
                    (adjusted_bar_tail + wave_shift) * self.progress_path_scale,
                    (adjusted_bar_head + wave_shift) * self.progress_path_scale,
                    path,
                    true,
                );

                // Translate and scale the draw path by the wave shift and the amplitude.
                let mut m = Matrix::new();
                m.translate(if wave_shift > 0.0 { -wave_shift } else { 0.0 }, (1.0 - amplitude) * half_height, 0.0);
                // The progressPathToDraw is a segment of the full progress path, which is
                // always in the maximum possible amplitude. This scaling will flatten the
                // wave to the given amplitude percentage.
                if amplitude != 1.0 {
                    m.scale(1.0, amplitude, 1.0);
                }
                path.transform(&m);
            }

            // While we draw the progress parts from left to right, we also draw the track parts
            // from right to left and update the nextEndTrackOffset on every pass.
            // Before that, we calculate the spacing between the active indicator and the track to
            // adjust it if needed when the progress is small.
            let adaptive_track_spacing =
                if active_indicator_visible { adjusted_track_gap_size + cap * 2.0 } else { adjusted_track_gap_size };
            if next_end_track_offset > adjusted_bar_head + adaptive_track_spacing {
                self.track_path_to_draw.line_to(cap.max(adjusted_bar_head + adaptive_track_spacing), half_height);
            }

            if bar_head > bar_tail {
                // Update the nextEndTrackOffset and move the path to prepare for the next draw.
                next_end_track_offset = cap.max(adjusted_bar_tail - adaptive_track_spacing);
                self.track_path_to_draw.move_to(next_end_track_offset, half_height);
            }
        }

        // Final track drawing, if needed. This will fill any track gaps to the left of the
        // progress.
        if next_end_track_offset > cap {
            self.track_path_to_draw.line_to(cap, half_height);
        }

        // Cache
        if let Some(current) = self.current_progress_fractions.as_mut() {
            current.copy_from_slice(progress_fractions);
        }
        self.current_amplitude = amplitude;
        self.current_wave_offset = wave_offset;
    }
}

/// What an animation calls each frame with its animatable (an `animateTo` block).
pub(crate) type OnFrame = Box<dyn for<'a> FnMut(&'a Animatable<f32, AnimationVector1D>)>;

/// `block` as an `animateTo` block.
pub(crate) fn on_frame_of(block: impl FnMut(&Animatable<f32, AnimationVector1D>) + 'static) -> Option<OnFrame> {
    Some(Box::new(block))
}

/// Compose's `fastRoundToInt` (Kotlin's `roundToInt`: a half up).
pub(crate) fn fast_round_to_int(value: f32) -> i32 {
    (value + 0.5).floor() as i32
}

// Minimum animation duration to ensure we don't overwhelm the CPU.
const MinAnimationDuration: i32 = 50;
