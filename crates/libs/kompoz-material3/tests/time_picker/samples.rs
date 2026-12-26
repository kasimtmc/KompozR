//! M15's TimePickerSamples.kt: TimePickerSample, TimeInputSample, TimePickerSwitchableSample.

use super::*;

/// The samples' `SimpleDateFormat("hh:mm a", Locale.getDefault()).format(cal.time)` (English: "03:30 PM").
pub(crate) fn hh_mm_a(hour: i32, minute: i32) -> String {
    let twelve = if hour % 12 == 0 { 12 } else { hour % 12 };
    format!("{twelve:02}:{minute:02} {}", if hour < 12 { "AM" } else { "PM" })
}

/// The samples' opening: "Set Time" with a snackbar host.
#[kompozable]
pub(crate) fn SampleScaffold(show: MutableState<bool>, snack_state: SnackbarHostState) {
    Box(
        propagate_min_constraints = false,
        content = move || {
            let show = show.clone();
            Button(move || show.set(true), modifier = Modifier.align(Alignment::Center), content = || Text("Set Time"));
            SnackbarHost(snack_state.clone());
        },
    );
}

/// The samples' confirm button: the time to the snackbar ("Entered time: …"), the dialog closed.
#[kompozable]
pub(crate) fn SampleConfirm(
    state: Rc<dyn TimePickerState>,
    show: MutableState<bool>,
    snack_state: SnackbarHostState,
    snack_scope: kompoz_coroutines::CoroutineScope,
    enabled: bool,
) {
    let scope = snack_scope;
    TextButton(
        move || {
            // (the sample's `state.isHourInputValid` statement, whose value it drops)
            let _ = state.is_hour_input_valid();
            let message = format!("Entered time: {}", hh_mm_a(state.hour(), state.minute()));
            let snack_state = snack_state.clone();
            scope.launch(async move {
                named_args!(snack_state.show_snackbar(message)).await;
            });
            show.set(false);
        },
        enabled = enabled,
        content = || Text("Ok"),
    );
}

/// TimePickerSample: a dial picker in a dialog; Ok (enabled while the input is valid) shows the time picked.
pub(crate) fn time_picker_sample() {
    let rule = KompozTestRule::new(kompozable_lambda!(|| {
        let show_time_picker = remember(|| mutable_state_of(false));
        let state = remember_time_picker_state();
        let snack_state = remember(SnackbarHostState::new);
        let snack_scope = kompoz_coroutines::remember_coroutine_scope();
        SampleScaffold(show_time_picker.clone(), snack_state.clone());
        if show_time_picker.get() {
            let (s1, s2, s3, st) =
                (show_time_picker.clone(), show_time_picker.clone(), show_time_picker.clone(), state.clone());
            TimePickerDialog(
                move || s1.set(false),
                move || {
                    SampleConfirm(st.clone(), s2.clone(), snack_state.clone(), snack_scope.clone(), st.is_input_valid())
                },
                || TimePickerDialogDefaults.Title(TimePickerDisplayMode::Picker),
                dismiss_button = Some(Rc::new(move || {
                    let s = s3.clone();
                    TextButton(move || s.set(false), content = || Text("Cancel"));
                })),
                mode_toggle_button = Some(Rc::new(|| {})),
                content = move || TimePicker(state.clone()),
            );
        }
    }));
    rule.on_node_with_text("Set Time").perform_click();
    rule.wait_for_idle();
    assert!(exists_text(&rule, "Select Time") && exists_dial(&rule, "12 o'clock"));
    dial(&rule, "3 o'clock").perform_click();
    settle(&rule);
    dial(&rule, "30 minutes").perform_click();
    settle(&rule);
    rule.on_node_with_text("PM").perform_click();
    rule.on_node_with_text("Ok").perform_click();
    rule.wait_for_idle();
    assert!(exists_text(&rule, "Entered time: 03:30 PM") && !exists_text(&rule, "Select Time"));
    // (the snackbar, over the button as the sample's Box lays them out, goes after its short duration)
    rule.advance_time_by(5000);
    rule.wait_for_idle();
    assert!(!exists_text(&rule, "Entered time: 03:30 PM"));
    rule.on_node_with_text("Set Time").perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("Cancel").perform_click();
    rule.wait_for_idle();
    assert!(!exists_text(&rule, "Select Time") && rule.host().overlay_count() == 0);
}

/// TimeInputSample: a time input in a dialog.
pub(crate) fn time_input_sample() {
    let rule = KompozTestRule::new(kompozable_lambda!(|| {
        let show_time_picker = remember(|| mutable_state_of(false));
        let state = remember_time_picker_state();
        let snack_state = remember(SnackbarHostState::new);
        let snack_scope = kompoz_coroutines::remember_coroutine_scope();
        SampleScaffold(show_time_picker.clone(), snack_state.clone());
        if show_time_picker.get() {
            let (s1, s2, s3, st) =
                (show_time_picker.clone(), show_time_picker.clone(), show_time_picker.clone(), state.clone());
            TimePickerDialog(
                move || s1.set(false),
                move || SampleConfirm(st.clone(), s2.clone(), snack_state.clone(), snack_scope.clone(), true),
                || TimePickerDialogDefaults.Title(TimePickerDisplayMode::Input),
                dismiss_button = Some(Rc::new(move || {
                    let s = s3.clone();
                    TextButton(move || s.set(false), content = || Text("Cancel"));
                })),
                mode_toggle_button = Some(Rc::new(|| {})),
                content = move || TimeInput(state.clone()),
            );
        }
    }));
    rule.on_node_with_text("Set Time").perform_click();
    rule.wait_for_idle();
    assert!(exists_text(&rule, "Enter Time"));
    // (the hour field has the focus, its caret at its start: "7" starts it over and is a whole hour)
    type_text(&rule, "7"); // on to the minute
    settle(&rule);
    type_text(&rule, "4");
    type_text(&rule, "5");
    rule.on_node_with_text("Ok").perform_click();
    rule.wait_for_idle();
    assert!(exists_text(&rule, "Entered time: 07:45 AM"), "{}", drawn(&rule));
}

/// TimePickerSwitchableSample: the dialog's display mode toggle switches between the dial and the input while the
/// screen is taller than `MinHeightForTimePicker` (Android's `LocalConfiguration.current.screenHeightDp`: the
/// window's height here); a shorter one gets the input and no toggle.
pub(crate) fn time_picker_switchable_sample() {
    let rule = KompozTestRule::new(kompozable_lambda!(|| {
        let show_time_picker = remember(|| mutable_state_of(false));
        let state = remember_time_picker_state();
        let snack_state = remember(SnackbarHostState::new);
        let snack_scope = kompoz_coroutines::remember_coroutine_scope();
        let display_mode = remember(|| mutable_state_of(TimePickerDisplayMode::Picker));
        let density = kompoz_ui::platform::LocalDensity.current();
        let screen_height =
            density.to_dp(kompoz_ui::platform::LocalWindowInfo.current().container_size().height as f32);
        SampleScaffold(show_time_picker.clone(), snack_state.clone());
        if show_time_picker.get() {
            let (s1, s2, s3, st) =
                (show_time_picker.clone(), show_time_picker.clone(), show_time_picker.clone(), state.clone());
            let (d1, d2, d3) = (display_mode.clone(), display_mode.clone(), display_mode.clone());
            TimePickerDialog(
                move || s1.set(false),
                move || SampleConfirm(st.clone(), s2.clone(), snack_state.clone(), snack_scope.clone(), true),
                move || TimePickerDialogDefaults.Title(d1.get()),
                dismiss_button = Some(Rc::new(move || {
                    let s = s3.clone();
                    TextButton(move || s.set(false), content = || Text("Cancel"));
                })),
                mode_toggle_button = Some(Rc::new(move || {
                    if screen_height > TimePickerDialogDefaults::MinHeightForTimePicker {
                        let d = d2.clone();
                        let shown = d.get();
                        TimePickerDialogDefaults.DisplayModeToggle(
                            move || {
                                d.set(if d.get() == TimePickerDisplayMode::Picker {
                                    TimePickerDisplayMode::Input
                                } else {
                                    TimePickerDisplayMode::Picker
                                })
                            },
                            shown,
                        );
                    }
                })),
                content = move || {
                    if d3.get() == TimePickerDisplayMode::Picker
                        && screen_height > TimePickerDialogDefaults::MinHeightForTimePicker
                    {
                        TimePicker(state.clone());
                    } else {
                        TimeInput(state.clone());
                    }
                },
            );
        }
    }));
    rule.on_node_with_text("Set Time").perform_click();
    rule.wait_for_idle();
    assert!(exists_text(&rule, "Select Time") && exists_dial(&rule, "12 o'clock"));
    rule.on_node_with_content_description("Switch to text input mode").perform_click();
    rule.wait_for_idle();
    assert!(exists_text(&rule, "Enter Time") && exists_described(&rule, "for hour"));
    assert!(!exists_dial(&rule, "12 o'clock"));
    rule.on_node_with_content_description("Switch to clock mode").perform_click();
    rule.wait_for_idle();
    assert!(exists_dial(&rule, "12 o'clock"));
    // A short window: the input, no toggle.
    rule.host().set_viewport_size(IntSize::new(800, 280));
    rule.wait_for_idle();
    assert!(exists_described(&rule, "for hour") && !exists_described(&rule, "Switch to text input mode"));
    rule.on_node_with_text("Ok").perform_click();
    rule.wait_for_idle();
    assert!(exists_text(&rule, "Entered time: 12:00 AM"), "{}", drawn(&rule));
}
