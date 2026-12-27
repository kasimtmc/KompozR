//! The sliders' states, as Compose's Slider.kt (material3 1.6) has them: [`SliderState`] (a draggable state: the
//! value, its track range and steps, where the thumb was pressed and dragged to; 1.6 took the callbacks out of the
//! state, into the sliders), [`RangeSliderState`] (the range's two ends), their remembered forms, the deprecated [`SliderPositions`], and the arithmetic they share (the ticks of
//! the steps, snapping to the nearest, scaling between a value range and pixels).
//!
//! Translated from Jetpack Compose's `androidx/compose/material3/Slider.kt` (Copyright 2022 The Android Open Source
//! Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see NOTICE).

// (the deprecated SliderPositions and its track are defined here, as Compose's are)
#![allow(deprecated)]

use kompoz_animation::{MutatePriority, MutatorMutex};
use kompoz_foundation::gestures::{DragBlock, DragScope, DraggableState, LocalFuture, Orientation};
use kompoz_graphics::{Offset, lerp};
use kompoz_runtime::kt::KtToString;
use kompoz_runtime::{
    MutableState, SavedValue, Saver, kompozable, list_saver, mutable_state_of, named, named_args,
    remember_saveable_with,
};
use kompoz_ui::util::{pack_floats, unpack_float1, unpack_float2};
use std::cell::Cell;
use std::fmt;
use std::ops::RangeInclusive;
use std::rc::Rc;

// ---------------------------------------------------------------------------------------------------------------
// SliderState

/// The state of a [`Slider`](crate::StateSlider) (Compose's SliderState): its `value` in `track_range` — snapped to
/// the nearest of `steps` evenly spread values between the range's ends (none: any value) unless
/// [`should_auto_snap`](SliderState::should_auto_snap) is off. It is the slider's [`DraggableState`]: a drag of it
/// (dispatched on its own, without a slider's callback) sets the value. A cheap handle: its clones are the same
/// state.
///
/// Make one with [`SliderState()`](fn@SliderState) or remember one with [`remember_slider_state`].
#[derive(Clone)]
pub struct SliderState {
    inner: Rc<SliderStateInner>,
}

struct SliderStateInner {
    steps: i32,
    track_range: RangeInclusive<f32>,
    value_state: MutableState<f32>,
    should_auto_snap: Cell<bool>,
    tick_fractions: Vec<f32>,
    total_width: MutableState<i32>,
    total_height: MutableState<i32>,
    is_rtl: Cell<bool>,
    is_focused: MutableState<bool>,
    thumb_width: MutableState<i32>,
    thumb_height: MutableState<i32>,
    orientation: Cell<Orientation>,
    reverse_vertical_direction: Cell<bool>,
    is_dragging: MutableState<bool>,
    raw_offset: MutableState<f32>,
    press_offset: MutableState<f32>,
    scroll_mutex: MutatorMutex,
}

impl PartialEq for SliderState {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }
}

impl fmt::Debug for SliderState {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "SliderState(value={}, steps={}, trackRange={:?})", self.value(), self.steps(), self.track_range())
    }
}

/// A slider's state (Compose's `SliderState(value, steps, trackRange)`): `value` (taken as it is: it isn't snapped
/// to the steps until it is set again), `steps` (at least 0) between `track_range`'s ends.
#[named(type)]
pub fn SliderState(
    #[default(0.0)] value: f32,
    #[default(0)] steps: i32,
    #[default(0.0..=1.0)] track_range: RangeInclusive<f32>,
) -> SliderState {
    SliderState::new(value, steps, track_range)
}

impl SliderState {
    /// [`SliderState()`](fn@SliderState) with all its parameters, for plain code.
    pub fn new(value: f32, steps: i32, track_range: RangeInclusive<f32>) -> SliderState {
        let tick_fractions = steps_to_tick_fractions(steps);
        let raw_offset = scale(*track_range.start(), *track_range.end(), value, 0.0, 0.0);
        SliderState {
            inner: Rc::new(SliderStateInner {
                steps,
                track_range,
                value_state: mutable_state_of(value),
                should_auto_snap: Cell::new(true),
                tick_fractions,
                total_width: mutable_state_of(0),
                total_height: mutable_state_of(0),
                is_rtl: Cell::new(false),
                is_focused: mutable_state_of(false),
                thumb_width: mutable_state_of(0),
                thumb_height: mutable_state_of(0),
                orientation: Cell::new(Orientation::Horizontal),
                reverse_vertical_direction: Cell::new(false),
                is_dragging: mutable_state_of(false),
                raw_offset: mutable_state_of(raw_offset),
                press_offset: mutable_state_of(0.0),
                scroll_mutex: MutatorMutex::new(),
            }),
        }
    }
}

impl SliderState {
    /// The value (Compose's `value`): read, it is observed.
    pub fn value(&self) -> f32 {
        self.inner.value_state.get()
    }

    /// Sets the value (Compose's `value =`): coerced into the range and snapped to the nearest step unless
    /// [`should_auto_snap`](SliderState::should_auto_snap) is off.
    pub fn set_value(&self, new_val: f32) {
        let value = if self.inner.should_auto_snap.get() { self.calculate_snapped_value(new_val) } else { new_val };
        self.inner.value_state.set(value);
    }

    fn calculate_snapped_value(&self, new_val: f32) -> f32 {
        let (start, end) = (*self.inner.track_range.start(), *self.inner.track_range.end());
        let coerced_value = coerce_in(new_val, start, end);
        snap_value_to_tick(coerced_value, &self.inner.tick_fractions, start, end)
    }

    /// The number of values between the range's ends the value snaps to (Compose's `steps`).
    pub fn steps(&self) -> i32 {
        self.inner.steps
    }

    /// The range of the values (Compose's `trackRange`, 1.5's `valueRange`).
    pub fn track_range(&self) -> RangeInclusive<f32> {
        self.inner.track_range.clone()
    }

    /// Whether a value set is snapped to the steps (Compose's `shouldAutoSnap`, true at first): off, a value set is
    /// kept as it is (to animate it to a step, say).
    pub fn should_auto_snap(&self) -> bool {
        self.inner.should_auto_snap.get()
    }

    /// Sets whether a value set is snapped to the steps (Compose's `shouldAutoSnap =`).
    pub fn set_should_auto_snap(&self, should_auto_snap: bool) {
        self.inner.should_auto_snap.set(should_auto_snap);
    }

    /// The value as a fraction of the range, 0 to 1 (Compose's `coercedValueAsFraction`).
    pub fn coerced_value_as_fraction(&self) -> f32 {
        let (start, end) = (*self.inner.track_range.start(), *self.inner.track_range.end());
        calc_fraction(start, end, coerce_in(self.value(), start, end))
    }

    /// Whether the thumb is being dragged (Compose's `isDragging`): read, it is observed.
    pub fn is_dragging(&self) -> bool {
        self.inner.is_dragging.get()
    }

    /// Its saver (Compose's `SliderState.Saver(steps, trackRange)`): the value; the steps and the range are given.
    pub fn Saver(steps: i32, track_range: RangeInclusive<f32>) -> Saver<SliderState> {
        list_saver(
            |it: &SliderState| vec![SavedValue::from(it.value())],
            move |it| Some(SliderState::new(it.first()?.as_f64()? as f32, steps, track_range.clone())),
        )
    }

    // ---- what the slider reads and sets (Compose's internal members) ----

    pub(crate) fn tick_fractions(&self) -> &[f32] {
        &self.inner.tick_fractions
    }

    pub(crate) fn is_rtl(&self) -> bool {
        self.inner.is_rtl.get()
    }

    pub(crate) fn set_is_rtl(&self, is_rtl: bool) {
        self.inner.is_rtl.set(is_rtl);
    }

    /// Whether the slider has the focus (Compose's internal `isFocused`: its inset focus ring pads the thumb).
    pub(crate) fn is_focused(&self) -> bool {
        self.inner.is_focused.get()
    }

    pub(crate) fn set_is_focused(&self, is_focused: bool) {
        self.inner.is_focused.set(is_focused);
    }

    pub(crate) fn thumb_width(&self) -> i32 {
        self.inner.thumb_width.get()
    }

    pub(crate) fn thumb_height(&self) -> i32 {
        self.inner.thumb_height.get()
    }

    pub(crate) fn set_thumb_size(&self, width: i32, height: i32) {
        self.inner.thumb_width.set(width);
        self.inner.thumb_height.set(height);
    }

    pub(crate) fn orientation(&self) -> Orientation {
        self.inner.orientation.get()
    }

    pub(crate) fn set_orientation(&self, orientation: Orientation) {
        self.inner.orientation.set(orientation);
    }

    pub(crate) fn reverse_vertical_direction(&self) -> bool {
        self.inner.reverse_vertical_direction.get()
    }

    pub(crate) fn set_reverse_vertical_direction(&self, reverse: bool) {
        self.inner.reverse_vertical_direction.set(reverse);
    }

    /// Compose's `updateDimensions`.
    pub(crate) fn update_dimensions(&self, new_total_width: i32, new_total_height: i32) {
        self.inner.total_width.set(new_total_width);
        self.inner.total_height.set(new_total_height);
    }

    pub(crate) fn set_is_dragging(&self, is_dragging: bool) {
        self.inner.is_dragging.set(is_dragging);
    }

    /// A delta of the thumb (Compose's internal `dispatchRawDeltaInternal`): the value under it, coerced into the
    /// track and snapped to the steps, given to `on_value_change` (none: set) where it changed.
    pub(crate) fn dispatch_raw_delta_internal(&self, delta: f32, on_value_change: Option<&dyn Fn(f32)>) {
        let i = &self.inner;
        let (max_px, min_px) = if i.orientation.get() == Orientation::Vertical {
            let max_px = (i.total_height.peek() as f32 - i.thumb_height.peek() as f32 / 2.0).max(0.0);
            (max_px, (i.thumb_height.peek() as f32 / 2.0).min(max_px))
        } else {
            let max_px = (i.total_width.peek() as f32 - i.thumb_width.peek() as f32 / 2.0).max(0.0);
            (max_px, (i.thumb_width.peek() as f32 / 2.0).min(max_px))
        };
        i.raw_offset.set(i.raw_offset.peek() + delta + i.press_offset.peek());
        i.press_offset.set(0.0);
        let offset_in_track = coerce_in(i.raw_offset.peek(), min_px, max_px);
        let scaled_user_value = self.calculate_snapped_value(self.scale_to_user_value(min_px, max_px, offset_in_track));
        if scaled_user_value != i.value_state.peek() {
            match on_value_change {
                Some(on_value_change) => on_value_change(scaled_user_value),
                None => self.set_value(scaled_user_value),
            }
        }
    }

    /// A press at `pos` (Compose's `onPress`): the next delta moves the thumb there.
    pub(crate) fn on_press(&self, pos: Offset) {
        let i = &self.inner;
        let to = if i.orientation.get() == Orientation::Vertical {
            if i.reverse_vertical_direction.get() { i.total_height.peek() as f32 - pos.y } else { pos.y }
        } else if i.is_rtl.get() {
            i.total_width.peek() as f32 - pos.x
        } else {
            pos.x
        };
        i.press_offset.set(to - i.raw_offset.peek());
    }

    fn scale_to_user_value(&self, min_px: f32, max_px: f32, offset: f32) -> f32 {
        scale(min_px, max_px, offset, *self.inner.track_range.start(), *self.inner.track_range.end())
    }
}

/// Puts `is_dragging` back however the drag ends (Compose's `finally { isDragging = false }`).
struct DraggingFlag(MutableState<bool>);

impl Drop for DraggingFlag {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

/// The drag scope of a slider's state (Compose's `dragScope` object): each delta is dispatched.
struct SliderDragScope(SliderState);

impl DragScope for SliderDragScope {
    fn drag_by(&self, pixels: f32) {
        self.0.dispatch_raw_delta_internal(pixels, None);
    }
}

impl DraggableState for SliderState {
    fn drag_block(&self, drag_priority: MutatePriority, block: DragBlock) -> LocalFuture<'_, ()> {
        let this = self.clone();
        // (Compose's `coroutineScope { … }` around it only scopes the block: nothing of its own here)
        Box::pin(async move {
            this.inner.is_dragging.set(true);
            let _finally = DraggingFlag(this.inner.is_dragging.clone());
            let scope: Rc<dyn DragScope> = Rc::new(SliderDragScope(this.clone()));
            named_args!(this.inner.scroll_mutex.mutate_with(scope, drag_priority, block)).await;
        })
    }

    fn dispatch_raw_delta(&self, delta: f32) {
        self.dispatch_raw_delta_internal(delta, None);
    }
}

/// A [`SliderState()`](fn@SliderState) remembered where it is called, and saved (its value) as the UI's state is
/// (Compose's `rememberSliderState(value, steps, trackRange)`).
#[kompozable]
pub fn remember_slider_state(
    #[default(0.0)] value: f32,
    #[default(0)] steps: i32,
    #[default(0.0..=1.0)] track_range: RangeInclusive<f32>,
) -> SliderState {
    let saver = SliderState::Saver(steps, track_range.clone());
    remember_saveable_with(&saver, move || SliderState::new(value, steps, track_range))
}

// ---------------------------------------------------------------------------------------------------------------
// RangeSliderState

/// The state of a [`RangeSlider`](crate::StateRangeSlider) (Compose's RangeSliderState): its range's ends,
/// `start_value` ≤ `end_value`, in `track_range`, each snapped to the nearest of `steps` evenly spread values between
/// the range's ends (none: any value). (1.6 renamed `activeRangeStart`/`activeRangeEnd` `startValue`/`endValue`,
/// `valueRange` `trackRange`, and took the callbacks out into the slider.) A cheap handle: its clones are the same
/// state.
///
/// Make one with [`RangeSliderState()`](fn@RangeSliderState) or remember one with [`remember_range_slider_state`].
#[derive(Clone)]
pub struct RangeSliderState {
    inner: Rc<RangeSliderStateInner>,
}

struct RangeSliderStateInner {
    steps: i32,
    track_range: RangeInclusive<f32>,
    start_value_state: MutableState<f32>,
    end_value_state: MutableState<f32>,
    tick_fractions: Vec<f32>,
    start_thumb_width: MutableState<f32>,
    start_thumb_height: MutableState<f32>,
    end_thumb_width: MutableState<f32>,
    end_thumb_height: MutableState<f32>,
    total_width: MutableState<i32>,
    raw_offset_start: MutableState<f32>,
    raw_offset_end: MutableState<f32>,
    is_dragging: MutableState<bool>,
    is_rtl: MutableState<bool>,
    is_start_focused: MutableState<bool>,
    is_end_focused: MutableState<bool>,
    max_px: MutableState<f32>,
    min_px: MutableState<f32>,
}

impl PartialEq for RangeSliderState {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }
}

impl fmt::Debug for RangeSliderState {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(
            f,
            "RangeSliderState(startValue={}, endValue={}, steps={}, trackRange={:?})",
            self.start_value(),
            self.end_value(),
            self.steps(),
            self.track_range()
        )
    }
}

/// A range slider's state (Compose's `RangeSliderState(startValue, endValue, steps, trackRange)`): the ends coerced
/// into `track_range` and put in order (not snapped to the steps until they are set again).
#[named(type)]
pub fn RangeSliderState(
    #[default(0.0)] start_value: f32,
    #[default(1.0)] end_value: f32,
    #[default(0)] steps: i32,
    #[default(0.0..=1.0)] track_range: RangeInclusive<f32>,
) -> RangeSliderState {
    RangeSliderState::new(start_value, end_value, steps, track_range)
}

impl RangeSliderState {
    /// [`RangeSliderState()`](fn@RangeSliderState) with all its parameters, for plain code.
    pub fn new(start_value: f32, end_value: f32, steps: i32, track_range: RangeInclusive<f32>) -> RangeSliderState {
        let (start, end) = (*track_range.start(), *track_range.end());
        let coerced_start = coerce_in_range(start_value, start, end);
        let coerced_end = coerce_in_range(end_value, start, end);
        RangeSliderState {
            inner: Rc::new(RangeSliderStateInner {
                steps,
                track_range,
                start_value_state: mutable_state_of(coerced_start.min(coerced_end)),
                end_value_state: mutable_state_of(coerced_start.max(coerced_end)),
                tick_fractions: steps_to_tick_fractions(steps),
                start_thumb_width: mutable_state_of(0.0),
                start_thumb_height: mutable_state_of(0.0),
                end_thumb_width: mutable_state_of(0.0),
                end_thumb_height: mutable_state_of(0.0),
                total_width: mutable_state_of(0),
                raw_offset_start: mutable_state_of(0.0),
                raw_offset_end: mutable_state_of(0.0),
                is_dragging: mutable_state_of(false),
                is_rtl: mutable_state_of(false),
                is_start_focused: mutable_state_of(false),
                is_end_focused: mutable_state_of(false),
                max_px: mutable_state_of(0.0),
                min_px: mutable_state_of(0.0),
            }),
        }
    }
}

impl RangeSliderState {
    /// The range's start (Compose's `startValue`): read, it is observed.
    pub fn start_value(&self) -> f32 {
        self.inner.start_value_state.get()
    }

    /// Sets the range's start (Compose's `startValue =`): coerced between the track's start and the range's end,
    /// snapped to the nearest step.
    pub fn set_start_value(&self, new_val: f32) {
        let coerced_value = coerce_in(new_val, *self.inner.track_range.start(), self.end_value());
        let snapped_value = snap_value_to_tick(
            coerced_value,
            &self.inner.tick_fractions,
            *self.inner.track_range.start(),
            *self.inner.track_range.end(),
        );
        self.inner.start_value_state.set(snapped_value);
    }

    /// The range's end (Compose's `endValue`): read, it is observed.
    pub fn end_value(&self) -> f32 {
        self.inner.end_value_state.get()
    }

    /// Sets the range's end (Compose's `endValue =`): coerced between the range's start and the track's end,
    /// snapped to the nearest step.
    pub fn set_end_value(&self, new_val: f32) {
        let coerced_value = coerce_in(new_val, self.start_value(), *self.inner.track_range.end());
        let snapped_value = snap_value_to_tick(
            coerced_value,
            &self.inner.tick_fractions,
            *self.inner.track_range.start(),
            *self.inner.track_range.end(),
        );
        self.inner.end_value_state.set(snapped_value);
    }

    /// The number of values between the range's ends the ends snap to (Compose's `steps`).
    pub fn steps(&self) -> i32 {
        self.inner.steps
    }

    /// The range of the values (Compose's `trackRange`).
    pub fn track_range(&self) -> RangeInclusive<f32> {
        self.inner.track_range.clone()
    }

    /// Its saver (Compose's `RangeSliderState.Saver(steps, trackRange)`): the ends; the steps and the range are given.
    pub fn Saver(steps: i32, track_range: RangeInclusive<f32>) -> Saver<RangeSliderState> {
        list_saver(
            |it: &RangeSliderState| vec![SavedValue::from(it.start_value()), SavedValue::from(it.end_value())],
            move |it| {
                Some(RangeSliderState::new(
                    it.first()?.as_f64()? as f32,
                    it.get(1)?.as_f64()? as f32,
                    steps,
                    track_range.clone(),
                ))
            },
        )
    }

    // ---- what the slider reads and sets (Compose's internal members) ----

    pub(crate) fn tick_fractions(&self) -> &[f32] {
        &self.inner.tick_fractions
    }

    pub(crate) fn start_thumb_width(&self) -> f32 {
        self.inner.start_thumb_width.get()
    }

    pub(crate) fn start_thumb_height(&self) -> f32 {
        self.inner.start_thumb_height.get()
    }

    pub(crate) fn end_thumb_width(&self) -> f32 {
        self.inner.end_thumb_width.get()
    }

    pub(crate) fn end_thumb_height(&self) -> f32 {
        self.inner.end_thumb_height.get()
    }

    pub(crate) fn set_start_thumb_size(&self, width: f32, height: f32) {
        self.inner.start_thumb_width.set(width);
        self.inner.start_thumb_height.set(height);
    }

    pub(crate) fn set_end_thumb_size(&self, width: f32, height: f32) {
        self.inner.end_thumb_width.set(width);
        self.inner.end_thumb_height.set(height);
    }

    pub(crate) fn total_width(&self) -> i32 {
        self.inner.total_width.peek()
    }

    pub(crate) fn set_total_width(&self, total_width: i32) {
        self.inner.total_width.set(total_width);
    }

    pub(crate) fn raw_offset_start(&self) -> f32 {
        self.inner.raw_offset_start.peek()
    }

    pub(crate) fn raw_offset_end(&self) -> f32 {
        self.inner.raw_offset_end.peek()
    }

    pub(crate) fn is_dragging(&self) -> bool {
        self.inner.is_dragging.peek()
    }

    pub(crate) fn set_is_dragging(&self, is_dragging: bool) {
        self.inner.is_dragging.set(is_dragging);
    }

    pub(crate) fn is_rtl(&self) -> bool {
        self.inner.is_rtl.peek()
    }

    pub(crate) fn set_is_rtl(&self, is_rtl: bool) {
        self.inner.is_rtl.set(is_rtl);
    }

    /// Whether the start thumb has the focus (Compose's internal `isStartFocused`).
    pub(crate) fn is_start_focused(&self) -> bool {
        self.inner.is_start_focused.get()
    }

    pub(crate) fn set_is_start_focused(&self, focused: bool) {
        self.inner.is_start_focused.set(focused);
    }

    /// Whether the end thumb has the focus (Compose's internal `isEndFocused`).
    pub(crate) fn is_end_focused(&self) -> bool {
        self.inner.is_end_focused.get()
    }

    pub(crate) fn set_is_end_focused(&self, focused: bool) {
        self.inner.is_end_focused.set(focused);
    }

    /// A drag of the start or the end thumb by `offset` px (Compose's `onDrag`): the thumb's place as a value of the
    /// track snapped to the steps (1.6 snaps the value, not the pixels), kept on its side of the other thumb; the
    /// range given to `on_value_change` (none: set) where it changed.
    pub(crate) fn on_drag(&self, is_start: bool, offset: f32, on_value_change: Option<&dyn Fn(SliderRange)>) {
        let i = &self.inner;
        let (min_px, max_px) = (i.min_px.peek(), i.max_px.peek());
        let (track_start, track_end) = (*i.track_range.start(), *i.track_range.end());
        let (start_value, end_value) = (i.start_value_state.peek(), i.end_value_state.peek());
        let scaled_user_value = if is_start {
            i.raw_offset_start.set(i.raw_offset_start.peek() + offset);
            i.raw_offset_end.set(self.scale_to_offset(min_px, max_px, end_value));
            let offset_end = i.raw_offset_end.peek();
            let offset_start = coerce_in(i.raw_offset_start.peek(), min_px, offset_end);
            let user_start = snap_value_to_tick(
                self.scale_to_user_value(min_px, max_px, offset_start),
                &i.tick_fractions,
                track_start,
                track_end,
            );
            SliderRange::new(user_start.min(end_value), end_value)
        } else {
            i.raw_offset_end.set(i.raw_offset_end.peek() + offset);
            i.raw_offset_start.set(self.scale_to_offset(min_px, max_px, start_value));
            let offset_start = i.raw_offset_start.peek();
            let offset_end = coerce_in(i.raw_offset_end.peek(), offset_start, max_px);
            let user_end = snap_value_to_tick(
                self.scale_to_user_value(min_px, max_px, offset_end),
                &i.tick_fractions,
                track_start,
                track_end,
            );
            SliderRange::new(start_value, user_end.max(start_value))
        };
        if scaled_user_value != SliderRange::new(start_value, end_value) {
            match on_value_change {
                Some(on_value_change) => on_value_change(scaled_user_value),
                None => {
                    self.set_start_value(scaled_user_value.start());
                    self.set_end_value(scaled_user_value.end_inclusive());
                }
            }
        }
    }

    /// The start as a fraction of the track (Compose's `coercedStartValueAsFraction`).
    pub(crate) fn coerced_start_value_as_fraction(&self) -> f32 {
        calc_fraction(*self.inner.track_range.start(), *self.inner.track_range.end(), self.start_value())
    }

    /// The end as a fraction of the track (Compose's `coercedEndValueAsFraction`).
    pub(crate) fn coerced_end_value_as_fraction(&self) -> f32 {
        calc_fraction(*self.inner.track_range.start(), *self.inner.track_range.end(), self.end_value())
    }

    /// The steps before the end thumb (Compose's `startSteps`).
    pub(crate) fn start_steps(&self) -> i32 {
        (self.inner.steps as f32 * self.coerced_end_value_as_fraction()).floor() as i32
    }

    /// The steps after the start thumb (Compose's `endSteps`).
    pub(crate) fn end_steps(&self) -> i32 {
        (self.inner.steps as f32 * (1.0 - self.coerced_start_value_as_fraction())).floor() as i32
    }

    // scales range offset from within minPx..maxPx to within trackRange.start..trackRange.end
    fn scale_to_user_value(&self, min_px: f32, max_px: f32, offset: f32) -> f32 {
        scale(min_px, max_px, offset, *self.inner.track_range.start(), *self.inner.track_range.end())
    }

    // scales float userValue within trackRange.start..trackRange.end to within minPx..maxPx
    fn scale_to_offset(&self, min_px: f32, max_px: f32, user_value: f32) -> f32 {
        scale(*self.inner.track_range.start(), *self.inner.track_range.end(), user_value, min_px, max_px)
    }

    /// The thumbs' span in px, and their places, from the latest measure (Compose's `updateMinMaxPx`): kept while
    /// dragged. Called by the measure and (1.6) as a press goes down; its reads are observed as Compose's are.
    pub(crate) fn update_min_max_px(&self) {
        let i = &self.inner;
        let new_max_px = (i.total_width.get() as f32 - i.end_thumb_width.get() / 2.0).max(0.0);
        let new_min_px = (i.start_thumb_width.get() / 2.0).min(new_max_px);
        if !i.is_dragging.get() {
            i.min_px.set(new_min_px);
            i.max_px.set(new_max_px);
            let (start, end) = (i.start_value_state.get(), i.end_value_state.get());
            i.raw_offset_start.set(self.scale_to_offset(new_min_px, new_max_px, start));
            i.raw_offset_end.set(self.scale_to_offset(new_min_px, new_max_px, end));
        }
    }
}

/// A [`RangeSliderState()`](fn@RangeSliderState) remembered where it is called, and saved (its ends) as the UI's
/// state is (Compose's `rememberRangeSliderState(startValue, endValue, steps, trackRange)`).
#[kompozable]
pub fn remember_range_slider_state(
    #[default(0.0)] start_value: f32,
    #[default(1.0)] end_value: f32,
    #[default(0)] steps: i32,
    #[default(0.0..=1.0)] track_range: RangeInclusive<f32>,
) -> RangeSliderState {
    let saver = RangeSliderState::Saver(steps, track_range.clone());
    remember_saveable_with(&saver, move || RangeSliderState::new(start_value, end_value, steps, track_range))
}

// ---------------------------------------------------------------------------------------------------------------
// SliderRange

/// A range of floats packed in one long (Compose's internal value class `SliderRange`): what a range slider's
/// changes carry. Equal by the bits of its ends.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct SliderRange {
    packed_value: i64,
}

impl SliderRange {
    /// Compose's `SliderRange.Unspecified`.
    pub(crate) const Unspecified: SliderRange = SliderRange { packed_value: pack_floats(f32::NAN, f32::NAN) };

    /// Compose's `SliderRange(start, endInclusive)`: `start` ≤ `end_inclusive` (or both NaN, unspecified).
    pub(crate) fn new(start: f32, end_inclusive: f32) -> SliderRange {
        let is_unspecified = start.is_nan() && end_inclusive.is_nan();
        assert!(is_unspecified || start <= end_inclusive, "start({start}) must be <= endInclusive({end_inclusive})");
        SliderRange { packed_value: pack_floats(start, end_inclusive) }
    }

    /// Compose's `SliderRange(range: ClosedFloatingPointRange<Float>)` (unused in Compose's material3 too).
    #[allow(dead_code)]
    pub(crate) fn of(range: RangeInclusive<f32>) -> SliderRange {
        let (start, end_inclusive) = (*range.start(), *range.end());
        let is_unspecified = start.is_nan() && end_inclusive.is_nan();
        assert!(
            is_unspecified || start <= end_inclusive,
            "ClosedFloatingPointRange<Float>.start({start}) must be <= ClosedFloatingPoint.endInclusive({end_inclusive})"
        );
        SliderRange { packed_value: pack_floats(start, end_inclusive) }
    }

    pub(crate) fn start(&self) -> f32 {
        // Explicitly compare against packed values to avoid auto-boxing of Size.Unspecified
        assert!(self.packed_value != SliderRange::Unspecified.packed_value, "SliderRange is unspecified");
        unpack_float1(self.packed_value)
    }

    pub(crate) fn end_inclusive(&self) -> f32 {
        // Explicitly compare against packed values to avoid auto-boxing of Size.Unspecified
        assert!(self.packed_value != SliderRange::Unspecified.packed_value, "SliderRange is unspecified");
        unpack_float2(self.packed_value)
    }

    /// Compose's `SliderRange.isSpecified`.
    pub(crate) fn is_specified(&self) -> bool {
        self.packed_value != SliderRange::Unspecified.packed_value
    }
}

impl fmt::Debug for SliderRange {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.is_specified() {
            write!(f, "{}..{}", self.start().kt_to_string(), self.end_inclusive().kt_to_string())
        } else {
            write!(f, "FloatRange.Unspecified")
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// SliderPositions (deprecated)

/// Where a slider's active range and ticks are (Compose's deprecated SliderPositions, what the deprecated
/// [`PositionsTrack`](crate::SliderDefaults::PositionsTrack) draws): the active range and the ticks as fractions of
/// the track. A cheap handle: its clones are the same.
#[deprecated(note = "Not necessary with the introduction of Slider state")]
#[derive(Clone)]
pub struct SliderPositions {
    active_range: MutableState<RangeInclusive<f32>>,
    tick_fractions: MutableState<Vec<f32>>,
}

#[allow(deprecated)]
impl PartialEq for SliderPositions {
    /// Equal active ranges and ticks (Compose's `equals`: Kotlin's `ClosedFloatRange` equality — empty ranges are
    /// all equal, else their ends by `==` — and `FloatArray.contentEquals`, the ticks by `floatToIntBits`: all NaNs one).
    fn eq(&self, other: &Self) -> bool {
        let (a, b) = (self.active_range.peek(), other.active_range.peek());
        let ranges_equal = (a.is_empty() && b.is_empty()) || (a.start() == b.start() && a.end() == b.end());
        let (x, y) = (self.tick_fractions.peek(), other.tick_fractions.peek());
        ranges_equal
            && x.len() == y.len()
            && x.iter().zip(&y).all(|(p, q)| p.to_bits() == q.to_bits() || (p.is_nan() && q.is_nan()))
    }
}

/// Compose's deprecated `SliderPositions(initialActiveRange, initialTickFractions)`.
#[deprecated(note = "Not necessary with the introduction of Slider state")]
#[allow(deprecated)]
#[named(type)]
pub fn SliderPositions(
    #[default(0.0..=1.0)] initial_active_range: RangeInclusive<f32>,
    #[default(Vec::new())] initial_tick_fractions: Vec<f32>,
) -> SliderPositions {
    SliderPositions {
        active_range: mutable_state_of(initial_active_range),
        tick_fractions: mutable_state_of(initial_tick_fractions),
    }
}

#[allow(deprecated)]
impl SliderPositions {
    /// The active range, as fractions of the track (Compose's `activeRange`): read, it is observed.
    pub fn active_range(&self) -> RangeInclusive<f32> {
        self.active_range.get()
    }

    /// The ticks, as fractions of the track (Compose's `tickFractions`): read, it is observed.
    pub fn tick_fractions(&self) -> Vec<f32> {
        self.tick_fractions.get()
    }

    /// (Compose's `internal set` of `activeRange`; nothing in Compose's material3 sets it either.)
    #[allow(dead_code)]
    pub(crate) fn set_active_range(&self, active_range: RangeInclusive<f32>) {
        self.active_range.set(active_range);
    }

    /// (Compose's `internal set` of `tickFractions`; nothing in Compose's material3 sets it either.)
    #[allow(dead_code)]
    pub(crate) fn set_tick_fractions(&self, tick_fractions: Vec<f32>) {
        self.tick_fractions.set(tick_fractions);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The arithmetic

/// Kotlin's `coerceIn(min, max)` of a float: `min` if below it, `max` if above it (a range of `min` > `max` is an
/// error).
pub(crate) fn coerce_in(value: f32, min: f32, max: f32) -> f32 {
    assert!(
        min <= max || min.is_nan() || max.is_nan(),
        "Cannot coerce value to an empty range: maximum {max} is less than minimum {min}."
    );
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

/// Kotlin's `coerceIn(range)` of a float in `lo..hi`: as [`coerce_in`], but an empty range (`lo` > `hi`, or a NaN
/// end) is an error.
#[track_caller]
pub(crate) fn coerce_in_range(value: f32, lo: f32, hi: f32) -> f32 {
    assert!(lo <= hi, "Cannot coerce value to an empty range: {}..{}.", lo.kt_to_string(), hi.kt_to_string());
    coerce_in(value, lo, hi)
}

/// The tick nearest `current` between `min_px` and `max_px`, or `current` without ticks (Compose's
/// `snapValueToTick`; 1.6 works each tick's place out in doubles from its index, so the ends and the steps are exact
/// rather than lerped from a float fraction; the first of two as near).
pub(crate) fn snap_value_to_tick(current: f32, tick_fractions: &[f32], min_px: f32, max_px: f32) -> f32 {
    if tick_fractions.is_empty() {
        return current;
    }
    let total_steps = (tick_fractions.len() - 1) as f64;
    let mut closest_value = current;
    let mut min_distance = f32::INFINITY;
    for i in 0..tick_fractions.len() {
        let tick_value = (min_px as f64 + (max_px as f64 - min_px as f64) * i as f64 / total_steps) as f32;
        let distance = (tick_value - current).abs();
        if distance < min_distance {
            min_distance = distance;
            closest_value = tick_value;
        }
    }
    closest_value
}

/// The fractions of `steps` steps' ticks, the ends included; none without steps (Compose's
/// `stepsToTickFractions`).
pub(crate) fn steps_to_tick_fractions(steps: i32) -> Vec<f32> {
    // (Kotlin's `FloatArray(steps + 2)` throws for a negative size)
    assert!(steps + 2 >= 0, "NegativeArraySizeException: {}", steps + 2);
    if steps == 0 { Vec::new() } else { (0..steps + 2).map(|it| it as f32 / (steps + 1) as f32).collect() }
}

// Scale x1 from a1..b1 range to a2..b2 range
pub(crate) fn scale(a1: f32, b1: f32, x1: f32, a2: f32, b2: f32) -> f32 {
    lerp(a2, b2, calc_fraction(a1, b1, x1))
}

// Calculate the 0..1 fraction that `pos` value represents between `a` and `b`
pub(crate) fn calc_fraction(a: f32, b: f32, pos: f32) -> f32 {
    coerce_in(if b - a == 0.0 { 0.0 } else { (pos - a) / (b - a) }, 0.0, 1.0)
}
