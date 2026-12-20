//! The time picker's state: [`TimePickerState`] (a trait, its states shared as `Rc<dyn TimePickerState>`) and its
//! extension properties, [`remember_time_picker_state`], the layout types and the selection mode.

use super::*;

/// The time picker state, `initial_hour`:`initial_minute` at first on a 24-hour clock or not (by default as the
/// platform's locale writes times), saved and restored (Compose's experimental `rememberTimePickerState`). Panics
/// (Compose's `require`) unless the hour is 0..=23 and the minute 0..=59.
///
/// Kotlin: `rememberTimePickerState(initialHour: Int = 0, initialMinute: Int = 0, is24Hour: Boolean = is24HourFormat): TimePickerState`
#[kompozable]
pub fn remember_time_picker_state(
    #[default(0)] initial_hour: i32,
    #[default(0)] initial_minute: i32,
    #[default(is_24_hour_format())] is_24_hour: bool,
) -> Rc<dyn TimePickerState> {
    let saver = TimePickerStateImpl::Saver();
    remember_saveable_with(&saver, move || {
        Rc::new(TimePickerStateImpl::new(initial_hour, initial_minute, is_24_hour, TimePickerSelectionMode::Hour))
    }) as Rc<dyn TimePickerState>
}

/// How a time picker is laid out (Compose's experimental value class `TimePickerLayoutType`): the hour and minute
/// beside the dial ([`Horizontal`](Self::Horizontal)) or above it ([`Vertical`](Self::Vertical)).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct TimePickerLayoutType(i32);

impl TimePickerLayoutType {
    /// The display beside the dial.
    pub const Horizontal: TimePickerLayoutType = TimePickerLayoutType(0);
    /// The display above the dial.
    pub const Vertical: TimePickerLayoutType = TimePickerLayoutType(1);
}

/// Compose's toString: the layout's name.
impl fmt::Display for TimePickerLayoutType {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match *self {
            TimePickerLayoutType::Horizontal => "Horizontal",
            TimePickerLayoutType::Vertical => "Vertical",
            _ => "Unknown",
        })
    }
}

impl fmt::Debug for TimePickerLayoutType {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// The state of a [`TimePicker`] or [`TimeInput`] (Compose's experimental interface `TimePickerState`): the time
/// picked (`hour` 0..=23, `minute` 0..=59), what is typed for them (`hour_input`, `minute_input`: what a time input's
/// fields hold, which may be out of range), whether it is a 24-hour clock, and which of the two is being picked.
/// [`remember_time_picker_state`] and [`TimePickerState()`](fn@TimePickerState) make the default one; shared as
/// `Rc<dyn TimePickerState>`, equal by identity.
pub trait TimePickerState: kompoz_runtime::kt::KtClassOf {
    /// The minute picked, 0..=59 (Compose's `minute`).
    fn minute(&self) -> i32;
    /// Sets the minute (Compose's `minute =`).
    fn set_minute(&self, value: i32);

    /// The hour picked, 0..=23 (Compose's `hour`).
    fn hour(&self) -> i32;
    /// Sets the hour (Compose's `hour =`).
    fn set_hour(&self, value: i32);

    /// The hour typed (Compose's `hourInput`): by default the hour.
    fn hour_input(&self) -> i32 {
        self.hour()
    }
    /// Sets the hour typed (Compose's `hourInput =`): by default the hour, if it is one of the clock's half of the
    /// day (0..=23 on a 24-hour clock; else 12..=23 in the afternoon, 0..=11 before).
    fn set_hour_input(&self, value: i32) {
        if is_valid_hour(self, value) {
            self.set_hour(value);
        }
    }

    /// The minute typed (Compose's `minuteInput`): by default the minute.
    fn minute_input(&self) -> i32 {
        self.minute()
    }
    /// Sets the minute typed (Compose's `minuteInput =`): by default the minute, if it is one (0..=59).
    fn set_minute_input(&self, value: i32) {
        if (0..=MaxMinuteValue).contains(&value) {
            self.set_minute(value);
        }
    }

    /// Whether it is a 24-hour clock (Compose's `is24hour`).
    fn is24hour(&self) -> bool;
    /// Sets whether it is a 24-hour clock (Compose's `is24hour =`).
    fn set_is24hour(&self, value: bool);

    /// Which of the hour and the minute is being picked (Compose's `selection`).
    fn selection(&self) -> TimePickerSelectionMode;
    /// Picks the hour or the minute (Compose's `selection =`).
    fn set_selection(&self, value: TimePickerSelectionMode);
}

impl PartialEq for dyn TimePickerState {
    /// The same state (Kotlin's `==` of an interface's instances without `equals`: their identity).
    fn eq(&self, other: &Self) -> bool {
        std::ptr::addr_eq(self, other)
    }
}

/// Compose's extension properties of `TimePickerState`: [`is_pm`](Self::is_pm), [`is_hour_input_valid`]
/// (Self::is_hour_input_valid), [`is_minute_input_valid`](Self::is_minute_input_valid), [`is_input_valid`]
/// (Self::is_input_valid).
pub trait TimePickerStateExt: TimePickerState {
    /// Whether the hour is past noon, 12..=23 (Compose's `isPm`).
    fn is_pm(&self) -> bool {
        self.hour() >= 12
    }

    /// Whether the hour typed is an hour of the clock's half of the day (Compose's `isHourInputValid`; 1.6 holds a
    /// 12-hour clock's to its half: 12..=23 in the afternoon, 0..=11 before).
    fn is_hour_input_valid(&self) -> bool {
        is_valid_hour(self, self.hour_input())
    }

    /// Whether the minute typed is a minute, 0..=59 (Compose's `isMinuteInputValid`).
    fn is_minute_input_valid(&self) -> bool {
        (0..=MaxMinuteValue).contains(&self.minute_input())
    }

    /// Whether both are (Compose's `isInputValid`).
    fn is_input_valid(&self) -> bool {
        self.is_minute_input_valid() && self.is_hour_input_valid()
    }
}

impl<S: TimePickerState + ?Sized> TimePickerStateExt for S {}

/// Whether `hour` is an hour of `state`'s clock (Compose's private `TimePickerState.isValidHour`): 0..=23 on a
/// 24-hour clock, else the half of the day the hour is in — 12..=23 in the afternoon, 0..=11 before.
pub(super) fn is_valid_hour<S: TimePickerState + ?Sized>(state: &S, hour: i32) -> bool {
    if state.is24hour() {
        (0..=MaxHourValue).contains(&hour)
    } else if state.is_pm() {
        (12..=MaxHourValue).contains(&hour)
    } else {
        (0..=11).contains(&hour)
    }
}

/// A time picker state, `initial_hour`:`initial_minute` on a 24-hour clock or not, picking `initial_selection` (the
/// hour unless told) at first, not remembered (Compose's experimental factory `TimePickerState(initialHour,
/// initialMinute, is24Hour, initialSelection = TimePickerSelectionMode.Hour)`, 1.6's; the overload without
/// `initialSelection` it hides for binary compatibility is this one's default). Panics (Compose's `require`) unless
/// the hour is 0..=23 and the minute 0..=59. Named as the trait, its builder is the trait object's (`#[named(dyn)]`).
///
/// Kotlin: `TimePickerState(initialHour: Int, initialMinute: Int, is24Hour: Boolean, initialSelection: TimePickerSelectionMode = TimePickerSelectionMode.Hour): TimePickerState`
#[named(dyn)]
pub fn TimePickerState(
    initial_hour: i32,
    initial_minute: i32,
    is_24_hour: bool,
    #[default(TimePickerSelectionMode::Hour)] initial_selection: TimePickerSelectionMode,
) -> Rc<dyn TimePickerState> {
    Rc::new(TimePickerStateImpl::new(initial_hour, initial_minute, is_24_hour, initial_selection))
}

/// Which of the hour and the minute a time picker is picking (Compose's experimental value class
/// `TimePickerSelectionMode`).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct TimePickerSelectionMode(i32);

impl TimePickerSelectionMode {
    /// The hour.
    pub const Hour: TimePickerSelectionMode = TimePickerSelectionMode(0);
    /// The minute.
    pub const Minute: TimePickerSelectionMode = TimePickerSelectionMode(1);

    /// Its value (Compose's `value`): 0 for the hour, 1 for the minute.
    pub fn value(&self) -> i32 {
        self.0
    }
}

/// Compose's toString: the mode's name.
impl fmt::Display for TimePickerSelectionMode {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match *self {
            TimePickerSelectionMode::Hour => "Hour",
            TimePickerSelectionMode::Minute => "Minute",
            _ => "",
        })
    }
}

impl fmt::Debug for TimePickerSelectionMode {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// The default state (Compose's private `TimePickerStateImpl`): snapshot states of the hour and minute and of what is
/// typed for them (setting the time sets those too), of the selection; whether it is a 24-hour clock is a plain
/// value (Compose's `var`).
struct TimePickerStateImpl {
    is24hour: Cell<bool>,
    selection: MutableState<TimePickerSelectionMode>,
    hour_state: MutableState<i32>,
    minute_state: MutableState<i32>,
    hour_input_state: MutableState<i32>,
    minute_input_state: MutableState<i32>,
}

impl TimePickerStateImpl {
    fn new(
        initial_hour: i32,
        initial_minute: i32,
        is_24_hour: bool,
        initial_selection: TimePickerSelectionMode,
    ) -> TimePickerStateImpl {
        assert!((0..=MaxHourValue).contains(&initial_hour), "initialHour should in [0..23] range");
        assert!((0..=MaxMinuteValue).contains(&initial_minute), "initialMinute should be in [0..59] range");
        TimePickerStateImpl {
            is24hour: Cell::new(is_24_hour),
            selection: mutable_state_of(initial_selection),
            hour_state: mutable_state_of(initial_hour),
            minute_state: mutable_state_of(initial_minute),
            hour_input_state: mutable_state_of(initial_hour),
            minute_input_state: mutable_state_of(initial_minute),
        }
    }

    /// Saves the hour, the minute, whether it is a 24-hour clock and (since 1.6) the selection's value (Compose's
    /// companion's `Saver()`); what was saved without the selection restores picking the hour.
    fn Saver() -> Saver<Rc<TimePickerStateImpl>> {
        Saver::new(
            |it: &Rc<TimePickerStateImpl>| {
                SavedValue::list([
                    SavedValue::Int(it.hour() as i64),
                    SavedValue::Int(it.minute() as i64),
                    SavedValue::Bool(it.is24hour()),
                    SavedValue::Int(it.selection().value() as i64),
                ])
            },
            |value| {
                let SavedValue::List(values) = value else { return None };
                let int = |v: &SavedValue| match v {
                    SavedValue::Int(i) => i32::try_from(*i).ok(),
                    _ => None,
                };
                let (hour, minute) = (int(values.first()?)?, int(values.get(1)?)?);
                let SavedValue::Bool(is_24_hour) = values.get(2)? else { return None };
                let initial_selection = if values.get(3).and_then(int) == Some(TimePickerSelectionMode::Minute.value())
                {
                    TimePickerSelectionMode::Minute
                } else {
                    TimePickerSelectionMode::Hour
                };
                Some(Rc::new(TimePickerStateImpl::new(hour, minute, *is_24_hour, initial_selection)))
            },
        )
    }
}

impl TimePickerState for TimePickerStateImpl {
    fn minute(&self) -> i32 {
        self.minute_state.get()
    }
    fn set_minute(&self, value: i32) {
        self.minute_state.set(value);
        self.minute_input_state.set(value);
    }

    fn hour(&self) -> i32 {
        self.hour_state.get()
    }
    fn set_hour(&self, value: i32) {
        self.hour_state.set(value);
        self.hour_input_state.set(value);
    }

    fn hour_input(&self) -> i32 {
        self.hour_input_state.get()
    }
    fn set_hour_input(&self, value: i32) {
        // (Compose's `super.hourInput = value`: the interface's setter)
        if is_valid_hour(self, value) {
            self.set_hour(value);
        }
        self.hour_input_state.set(value);
    }

    fn minute_input(&self) -> i32 {
        self.minute_input_state.get()
    }
    fn set_minute_input(&self, value: i32) {
        // (Compose's `super.minuteInput = value`: the interface's setter)
        if (0..=MaxMinuteValue).contains(&value) {
            self.set_minute(value);
        }
        self.minute_input_state.set(value);
    }

    fn is24hour(&self) -> bool {
        self.is24hour.get()
    }
    fn set_is24hour(&self, value: bool) {
        self.is24hour.set(value);
    }

    fn selection(&self) -> TimePickerSelectionMode {
        self.selection.get()
    }
    fn set_selection(&self, value: TimePickerSelectionMode) {
        self.selection.set(value);
    }
}
