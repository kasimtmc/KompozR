//! The state: the time and what is typed, an app's own state, the locale's clock, saving and restoring (the
//! selection too), a 12-hour clock's halves.

use super::*;

/// A state the app makes itself, of what it must (Kotlin's interface's default `hourInput`/`minuteInput`: the time
/// itself, set only to a time).
pub(crate) struct OwnState {
    hour: std::cell::Cell<i32>,
    minute: std::cell::Cell<i32>,
}

impl TimePickerState for OwnState {
    fn minute(&self) -> i32 {
        self.minute.get()
    }
    fn set_minute(&self, value: i32) {
        self.minute.set(value);
    }
    fn hour(&self) -> i32 {
        self.hour.get()
    }
    fn set_hour(&self, value: i32) {
        self.hour.set(value);
    }
    fn is24hour(&self) -> bool {
        true
    }
    fn set_is24hour(&self, _: bool) {}
    fn selection(&self) -> TimePickerSelectionMode {
        TimePickerSelectionMode::Hour
    }
    fn set_selection(&self, _: TimePickerSelectionMode) {}
}

pub(crate) fn time_picker_states_hold_the_time_and_what_is_typed() {
    let s = TimePickerState(21, 5, false);
    assert_eq!((s.hour(), s.minute(), s.is24hour(), s.selection()), (21, 5, false, TimePickerSelectionMode::Hour));
    assert!(s.is_pm() && s.is_input_valid());
    // What is typed is kept as typed; the time only when it is one.
    s.set_hour_input(30);
    assert_eq!((s.hour(), s.hour_input()), (21, 30));
    assert!(!s.is_hour_input_valid() && !s.is_input_valid());
    s.set_hour(8); // setting the time sets what is typed
    assert_eq!((s.hour(), s.hour_input()), (8, 8));
    assert!(!s.is_pm() && s.is_input_valid());
    s.set_minute_input(-1);
    assert_eq!((s.minute(), s.minute_input()), (5, -1));
    assert!(!s.is_minute_input_valid());
    s.set_minute_input(59);
    assert_eq!((s.minute(), s.minute_input()), (59, 59));
    s.set_is24hour(true);
    s.set_selection(TimePickerSelectionMode::Minute);
    assert!(s.is24hour() && s.selection() == TimePickerSelectionMode::Minute);
    // Equal by identity.
    let other = TimePickerState(8, 59, true);
    assert!(*s == *s.clone() && *s != *other);
    // The interface's defaults: what is typed is the time.
    let own = OwnState { hour: std::cell::Cell::new(7), minute: std::cell::Cell::new(45) };
    own.set_hour_input(24);
    own.set_minute_input(12);
    assert_eq!((own.hour(), own.hour_input(), own.minute(), own.minute_input()), (7, 7, 12, 12));
    // Compose's `require`s (the panics' messages kept quiet).
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let (bad_hour, bad_minute) = (
        std::panic::catch_unwind(|| TimePickerState(24, 0, true)).is_err(),
        std::panic::catch_unwind(|| TimePickerState(0, 60, true)).is_err(),
    );
    std::panic::set_hook(hook);
    assert!(bad_hour && bad_minute);
    // The value classes: their values and names.
    assert_eq!((TimePickerSelectionMode::Hour.value(), TimePickerSelectionMode::Minute.value()), (0, 1));
    assert_eq!(format!("{} {}", TimePickerSelectionMode::Hour, TimePickerSelectionMode::Minute), "Hour Minute");
    assert_eq!(
        format!("{} {:?}", TimePickerLayoutType::Horizontal, TimePickerLayoutType::Vertical),
        "Horizontal Vertical"
    );
    assert_eq!(format!("{} {}", TimePickerDisplayMode::Picker, TimePickerDisplayMode::Input), "Picker Input");
}

/// The state of a time input shown or not (for the save and restore below).
pub(crate) fn saved_time_input(shown: &MutableState<bool>, cell: &StateCell) -> impl Content + 'static {
    let (shown, cell) = (shown.clone(), cell.clone());
    kompozable_lambda!(move || {
        if shown.get() {
            let s = remember_time_picker_state(initial_hour = 10, initial_minute = 20, is_24_hour = true);
            *cell.borrow_mut() = Some(s.clone());
            TimeInput(s);
        }
    })
}

/// `rememberTimePickerState()`'s clock is the locale's (Compose for desktop: the locale's CLDR time format):
/// English's 12 hours, Turkish's 24; the time and the clock, and what a time input's fields hold, are saved with the
/// host.
pub(crate) fn time_picker_states_take_the_locales_clock_and_are_saved() {
    let (en, tr, given) = (state_cell(), state_cell(), state_cell());
    let (e, t, g) = (en.clone(), tr.clone(), given.clone());
    let _rule = KompozTestRule::new(kompozable_lambda!(move || {
        *e.borrow_mut() = Some(remember_time_picker_state());
        let t = t.clone();
        Turkish(move || *t.borrow_mut() = Some(remember_time_picker_state()));
        *g.borrow_mut() = Some(remember_time_picker_state(initial_hour = 13, is_24_hour = true));
    }));
    let (en, tr, given) = (state_of(&en), state_of(&tr), state_of(&given));
    assert_eq!((en.hour(), en.minute(), en.is24hour()), (0, 0, false));
    assert!(tr.is24hour());
    assert_eq!((given.hour(), given.minute(), given.is24hour()), (13, 0, true));

    let bytes = {
        let (shown, cell) = (mutable_state_of(true), state_cell());
        let rule = KompozTestRule::new(saved_time_input(&shown, &cell));
        let s = state_of(&cell);
        s.set_hour(17);
        s.set_minute(42);
        s.set_is24hour(false);
        rule.wait_for_idle();
        // (the hour field has the focus, its caret at its start: emptied, the afternoon's 12)
        key(&rule, Key::Delete);
        key(&rule, Key::Delete);
        rule.host().save_state()
    };
    let (shown, cell) = (mutable_state_of(false), state_cell());
    let rule = KompozTestRule::new(saved_time_input(&shown, &cell));
    rule.host().restore_state(&bytes);
    shown.set(true);
    rule.wait_for_idle();
    let s = state_of(&cell);
    assert_eq!((s.hour(), s.minute(), s.is24hour()), (12, 42, false));
    // (what the hour field held, nothing: its value is saved apart from the state)
    rule.on_node_with_content_description("for hour").assert_text_equals(&[""]);
}

/// 1.6's states: the selection is saved and restored, a 12-hour clock's hour typed is valid only in its half of the
/// day, the factory takes the selection to start on; setting the time (not only typing it) turns the dial.
pub(crate) fn time_picker_states_save_the_selection_and_hold_twelve_hour_halves() {
    let s = named_args!(TimePickerState(21, 5, false, initial_selection = TimePickerSelectionMode::Minute));
    assert_eq!(s.selection(), TimePickerSelectionMode::Minute);
    // In the afternoon the hours typed are 12..=23; 9 isn't one.
    s.set_hour_input(9);
    assert_eq!((s.hour(), s.hour_input()), (21, 9));
    assert!(!s.is_hour_input_valid());
    s.set_hour_input(13);
    assert_eq!((s.hour(), s.hour_input()), (13, 13));
    // A 24-hour clock takes any.
    s.set_is24hour(true);
    s.set_hour_input(9);
    assert_eq!(s.hour(), 9);

    let bytes = {
        let (shown, cell) = (mutable_state_of(true), state_cell());
        let rule = KompozTestRule::new(saved_time_input(&shown, &cell));
        state_of(&cell).set_selection(TimePickerSelectionMode::Minute);
        rule.wait_for_idle();
        rule.host().save_state()
    };
    let (shown, cell) = (mutable_state_of(false), state_cell());
    let rule = KompozTestRule::new(saved_time_input(&shown, &cell));
    rule.host().restore_state(&bytes);
    shown.set(true);
    rule.wait_for_idle();
    assert_eq!(state_of(&cell).selection(), TimePickerSelectionMode::Minute);

    // The dial follows the time set from outside: the selector over the new hour.
    let cell = state_cell();
    let c = cell.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let s = remember_time_picker_state(initial_hour = 9, initial_minute = 30, is_24_hour = false);
        *c.borrow_mut() = Some(s.clone());
        TimePicker(s, layout_type = TimePickerLayoutType::Vertical);
    }));
    state_of(&cell).set_hour(4);
    settle(&rule);
    assert_eq!(selected(&rule, "4 o'clock"), Some(true));
    assert_eq!(selected(&rule, "9 o'clock"), Some(false));
}
