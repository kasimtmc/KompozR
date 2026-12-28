//! The dial's state (Compose's `AnalogTimePickerState`): the selector's angle animated round the dial, and the
//! angle arithmetic that turns it into an hour or a minute.
//!
//! Closely adapted, in whole or in part, from Jetpack Compose's `androidx/compose/material3/TimePicker.kt` (Copyright
//! 2023 The Android Open Source Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see
//! NOTICE).

use super::*;

/// Compose's `Ref<Boolean>` of whether the time was changed by the user (the picker's own changes set it false).
pub(super) type UserOverride = Rc<Cell<Option<bool>>>;

/// The state of the dial (Compose's internal `AnalogTimePickerState`): `state` itself (Kotlin's `TimePickerState by
/// state`) but for the time, whose setting turns the dial too (what is typed sets the time); the dial's diameter;
/// whether the dial's numbers take the focus (`is_dial_focusable`: once the hour or minute box was activated from
/// the keyboard) and the focus requesters of the selected number, the hour and minute boxes and the AM/PM toggle,
/// which the keyboard moves the focus between; the hour's and the minute's angles and the selector's animated angle
/// (radians, 0 at 3 o'clock, clockwise).
pub(crate) struct AnalogTimePickerState {
    pub(crate) state: Rc<dyn TimePickerState>,
    pub(crate) user_override: UserOverride,
    current_diameter: MutableState<Dp>,
    is_dial_focusable: MutableState<bool>,
    pub(crate) dial_focus_requester: FocusRequester,
    pub(crate) hour_node_focus_requester: FocusRequester,
    pub(crate) minute_node_focus_requester: FocusRequester,
    pub(crate) am_pm_node_focus_requester: FocusRequester,
    hour_angle: Cell<f32>,
    minute_angle: Cell<f32>,
    /// (Compose's `private var anim by mutableStateOf(Animatable(hourAngle))`: replaced as the time is set; an
    /// animatable isn't a snapshot value here, so a snapshot counter of its replacements is what readers observe)
    anim: RefCell<Animatable<f32, AnimationVector1D>>,
    anim_generation: MutableState<u64>,
    mutex: MutatorMutex,
}

impl AnalogTimePickerState {
    pub(crate) fn new(state: Rc<dyn TimePickerState>, user_override: UserOverride) -> AnalogTimePickerState {
        let hour_angle = RadiansPerHour * (state.hour() % 12) as f32 - FullCircle / 4.0;
        let minute_angle = RadiansPerMinute * state.minute() as f32 - FullCircle / 4.0;
        AnalogTimePickerState {
            state,
            user_override,
            current_diameter: mutable_state_of(Dp(0.0)),
            hour_angle: Cell::new(hour_angle),
            minute_angle: Cell::new(minute_angle),
            is_dial_focusable: mutable_state_of(false),
            dial_focus_requester: FocusRequester::new(),
            hour_node_focus_requester: FocusRequester::new(),
            minute_node_focus_requester: FocusRequester::new(),
            am_pm_node_focus_requester: FocusRequester::new(),
            anim: RefCell::new(Animatable(hour_angle)),
            anim_generation: mutable_state_of(0),
            mutex: MutatorMutex::new(),
        }
    }

    /// Whether the dial's numbers take the focus (Compose's `isDialFocusable`).
    pub(crate) fn is_dial_focusable(&self) -> bool {
        self.is_dial_focusable.get()
    }

    pub(crate) fn set_is_dial_focusable(&self, value: bool) {
        self.is_dial_focusable.set(value);
    }

    /// Replaces the selector's animatable by one at `angle` (Compose's `anim = Animatable(angle)`).
    fn replace_anim(&self, angle: f32) {
        *self.anim.borrow_mut() = Animatable(angle);
        self.anim_generation.set(self.anim_generation.peek().wrapping_add(1));
    }

    /// The dial's diameter as last measured (Compose's `currentDiameter`).
    pub(crate) fn current_diameter(&self) -> Dp {
        self.current_diameter.get()
    }

    pub(crate) fn set_current_diameter(&self, value: Dp) {
        self.current_diameter.set(value);
    }

    /// The selector's angle (Compose's `currentAngle`).
    pub(crate) fn current_angle(&self) -> f32 {
        self.anim().value()
    }

    fn anim(&self) -> Animatable<f32, AnimationVector1D> {
        // (reading Compose's `anim` state)
        self.anim_generation.get();
        self.anim.borrow().clone()
    }

    /// Turns the selector to the picked hour or minute along `animation_spec`, if it isn't there (Compose's
    /// `animateToCurrent`).
    pub(crate) async fn animate_to_current(self: Rc<Self>, animation_spec: Arc<dyn AnimationSpec<f32>>) {
        if !self.is_updated() {
            return;
        }
        let end = if self.selection() == TimePickerSelectionMode::Hour {
            self.end_value_for_animation(self.hour_angle.get())
        } else {
            self.end_value_for_animation(self.minute_angle.get())
        };
        let anim = self.anim();
        let mutation = async move {
            named_args!(anim.animate_to(end, animation_spec = animation_spec)).await;
        };
        named_args!(self.mutex.mutate(MutatePriority::PreventUserInput, mutation)).await;
    }

    /// Whether the selector isn't headed for what is picked (Compose's private `isUpdated`).
    fn is_updated(&self) -> bool {
        let target = normalize(self.anim().target_value());
        if self.selection() == TimePickerSelectionMode::Hour && target == normalize(self.hour_angle.get()) {
            return false;
        }
        if self.selection() == TimePickerSelectionMode::Minute && target == normalize(self.minute_angle.get()) {
            return false;
        }
        true
    }

    /// The numbers on the dial (Compose's `clockFaceValues`): the minutes in fives or the hours.
    pub(crate) fn clock_face_values(&self) -> &'static [i32] {
        if self.selection() == TimePickerSelectionMode::Minute { &Minutes } else { &Hours }
    }

    /// The angle to animate to for `new`, the shorter way round from where the selector is (Compose's private
    /// `endValueForAnimation`).
    fn end_value_for_animation(&self, new: f32) -> f32 {
        let value = self.anim().value();
        // The angular difference, between -π and π.
        let mut diff = value - new;
        while diff > HalfCircle {
            diff -= FullCircle;
        }
        while diff <= -HalfCircle {
            diff += FullCircle;
        }
        value - diff
    }

    /// Takes the selector to what is picked along `animation_spec` as a gesture ends (Compose's `onGestureEnd`).
    pub(crate) async fn on_gesture_end(self: Rc<Self>, animation_spec: Arc<dyn AnimationSpec<f32>>) {
        let end = self.end_value_for_animation(if self.selection() == TimePickerSelectionMode::Hour {
            self.hour_angle.get()
        } else {
            self.minute_angle.get()
        });
        let anim = self.anim();
        let mutation = async move {
            named_args!(anim.animate_to(end, animation_spec = animation_spec)).await;
        };
        named_args!(self.mutex.mutate(MutatePriority::PreventUserInput, mutation)).await;
    }

    /// Picks the hour or the minute at `angle` (radians from 12 o'clock, clockwise) and turns the selector there, at
    /// once or (`animate`) along `animation_spec` (Compose's `rotateTo`); the user's doing.
    pub(crate) async fn rotate_to(
        self: Rc<Self>,
        angle: f32,
        animation_spec: Arc<dyn AnimationSpec<f32>>,
        animate: bool,
    ) {
        self.user_override.set(Some(false));
        let this = self.clone();
        let mutation = async move {
            if this.selection() == TimePickerSelectionMode::Hour {
                this.hour_angle.set((to_hour(angle) % 12) as f32 * RadiansPerHour);
                this.state.set_hour_input(to_hour(this.hour_angle.get()) % 12 + if this.is_pm() { 12 } else { 0 });
            } else {
                this.minute_angle.set(to_minute(angle) as f32 * RadiansPerMinute);
                this.state.set_minute_input(to_minute(this.minute_angle.get()));
            }

            let anim = this.anim();
            if !animate {
                anim.snap_to(offset_angle(angle)).await;
            } else {
                let end_angle = this.end_value_for_animation(offset_angle(angle));
                named_args!(anim.animate_to(end_angle, animation_spec = animation_spec)).await;
            }
        };
        named_args!(self.mutex.mutate(MutatePriority::UserInput, mutation)).await;
    }
}

/// `TimePickerState by state`, but for the time: setting it sets its angle, and the selector there at once if it is
/// being picked; what is typed is the state's, and setting it sets the time (Compose 1.6's overrides: the hour and
/// the minute themselves turn the dial, whoever sets them).
impl TimePickerState for AnalogTimePickerState {
    fn minute(&self) -> i32 {
        self.state.minute()
    }
    fn set_minute(&self, value: i32) {
        self.minute_angle.set(RadiansPerMinute * value as f32 - FullCircle / 4.0);
        self.state.set_minute(value);
        if self.selection() == TimePickerSelectionMode::Minute {
            self.replace_anim(self.minute_angle.get());
        }
    }

    fn minute_input(&self) -> i32 {
        self.state.minute_input()
    }
    fn set_minute_input(&self, value: i32) {
        self.set_minute(value);
    }

    fn hour(&self) -> i32 {
        self.state.hour()
    }
    fn set_hour(&self, value: i32) {
        self.hour_angle.set(RadiansPerHour * (value % 12) as f32 - FullCircle / 4.0);
        self.state.set_hour(value);
        if self.selection() == TimePickerSelectionMode::Hour {
            self.replace_anim(self.hour_angle.get());
        }
    }

    fn hour_input(&self) -> i32 {
        self.state.hour_input()
    }
    fn set_hour_input(&self, value: i32) {
        self.set_hour(value);
    }

    fn is24hour(&self) -> bool {
        self.state.is24hour()
    }
    fn set_is24hour(&self, value: bool) {
        self.state.set_is24hour(value);
    }
    fn selection(&self) -> TimePickerSelectionMode {
        self.state.selection()
    }
    fn set_selection(&self, value: TimePickerSelectionMode) {
        self.state.set_selection(value);
    }
}

/// As it enters the composition, the angles of the state's time and the selector at the one being picked.
impl RememberObserver for AnalogTimePickerState {
    fn on_remembered(&self) {
        self.hour_angle.set(RadiansPerHour * (self.state.hour() % 12) as f32 - FullCircle / 4.0);
        self.minute_angle.set(RadiansPerMinute * self.state.minute() as f32 - FullCircle / 4.0);
        self.replace_anim(if self.state.selection() == TimePickerSelectionMode::Hour {
            self.hour_angle.get()
        } else {
            self.minute_angle.get()
        });
    }
}

/// `angle` in 0..2π (Compose's private `Float.normalize`, in doubles as Kotlin's `% (2 * PI)` is).
fn normalize(angle: f32) -> f32 {
    let mut normalized_angle = angle as f64 % (2.0 * std::f64::consts::PI);
    if normalized_angle < 0.0 {
        normalized_angle += 2.0 * std::f64::consts::PI;
    }
    normalized_angle as f32
}

/// The hour (0..=11) an angle from 3 o'clock points at (Compose's private `Float.toHour`).
fn to_hour(angle: f32) -> i32 {
    let hour_offset: f32 = RadiansPerHour / 2.0;
    let total_offset = hour_offset as f64 + QuarterCircle;
    ((angle as f64 + total_offset) / RadiansPerHour as f64) as i32 % 12
}

/// The minute (0..=59) an angle from 3 o'clock points at (Compose's private `Float.toMinute`).
fn to_minute(angle: f32) -> i32 {
    let minute_offset: f32 = RadiansPerMinute / 2.0;
    let total_offset = minute_offset as f64 + QuarterCircle;
    ((angle as f64 + total_offset) / RadiansPerMinute as f64) as i32 % 60
}

/// An angle from 12 o'clock as one from 3 o'clock, in 0..2π (Compose's private `offsetAngle`).
fn offset_angle(angle: f32) -> f32 {
    let ret = angle + QuarterCircle as f32;
    if ret < 0.0 { ret + FullCircle } else { ret }
}

/// The hour shown (Compose's internal `TimePickerState.hourForDisplay`): 0..=23 on a 24-hour clock, else 1..=12.
pub(crate) fn hour_for_display(state: &dyn TimePickerState) -> i32 {
    if state.is24hour() {
        state.hour() % 24
    } else if state.hour() % 12 == 0 {
        12
    } else if state.is_pm() {
        state.hour() - 12
    } else {
        state.hour()
    }
}

/// On a 24-hour clock's hours, the ring at (`x`, `y`) picks the hour's half of the day: the inner ring (nearer
/// `center` than `max_dist`) the afternoon's (Compose's private `TimePickerState.moveSelector`).
pub(super) fn move_selector(state: &dyn TimePickerState, x: f32, y: f32, max_dist: f32, center: IntOffset) {
    if state.selection() == TimePickerSelectionMode::Hour && state.is24hour() {
        let current_dist = dist(x, y, center.x, center.y);
        if state.is_pm() {
            state.set_hour(state.hour() - if current_dist >= max_dist { 12 } else { 0 });
        } else {
            state.set_hour(state.hour() + if current_dist < max_dist { 12 } else { 0 });
        }
    }
}

/// A tap on the dial at (`x`, `y`) (Compose's private `AnalogTimePickerState.onTap`): picks the nearest hour or
/// five minutes, turns the selector there along `animation_spec`, and with `auto_switch_to_minute` moves on to the
/// minutes (from the hours a tenth of a second later).
pub(super) async fn on_tap(
    state: Rc<AnalogTimePickerState>,
    x: f32,
    y: f32,
    max_dist: f32,
    auto_switch_to_minute: bool,
    center: IntOffset,
    animation_spec: Arc<dyn AnimationSpec<f32>>,
) {
    let mut angle = atan(y - center.y as f32, x - center.x as f32);
    if state.selection() == TimePickerSelectionMode::Minute {
        angle = (angle / RadiansPerMinute / 5.0).round_ties_even() * 5.0 * RadiansPerMinute;
    } else {
        angle = (angle / RadiansPerHour).round_ties_even() * RadiansPerHour;
    }

    move_selector(&*state, x, y, max_dist, center);
    state.clone().rotate_to(angle, animation_spec, true).await;

    if state.selection() == TimePickerSelectionMode::Hour && auto_switch_to_minute {
        delay_ms(100).await;
    }

    if auto_switch_to_minute {
        state.set_selection(TimePickerSelectionMode::Minute);
    }
}

/// Where the selector's middle is on the dial (Compose's internal `AnalogTimePickerState.selectorPos`): on the
/// outer ring, or the inner one for a 24-hour clock's afternoon hours.
pub(crate) fn selector_pos(state: &AnalogTimePickerState) -> DpOffset {
    let current_diameter = state.current_diameter();
    let scale: f32 = current_diameter / TimePickerTokens::ClockDialContainerSize;
    let handle_radius_dp = (TimePickerTokens::ClockDialSelectorHandleContainerSize / 2.0) * scale;
    let ring = if state.is24hour() && state.is_pm() && state.selection() == TimePickerSelectionMode::Hour {
        current_diameter * InnerCircleToSizeRatio
    } else {
        current_diameter * OuterCircleToSizeRatio
    };
    let selector_length = (ring - handle_radius_dp).coerce_at_least(Dp(0.0));

    let length = selector_length + handle_radius_dp;
    let current_angle = state.current_angle();
    let offset_x = length * cosf(current_angle) + current_diameter / 2.0;
    let offset_y = length * sinf(current_angle) + current_diameter / 2.0;

    DpOffset::new(offset_x, offset_y)
}
