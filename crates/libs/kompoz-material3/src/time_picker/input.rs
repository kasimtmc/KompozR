//! The text input ([`TimeInput`]'s): its hour and minute fields, what they accept as typed, their supporting
//! text and what happens when what is typed is wrong.
//!
//! Closely adapted, in whole or in part, from Jetpack Compose's `androidx/compose/material3/TimePicker.kt` (Copyright
//! 2023 The Android Open Source Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see
//! NOTICE).

use super::*;

/// Whether a key typed into the hour field moves on to the minute (Compose's private `shouldSwitchFocusToMinute`): a
/// digit typed with the caret after a full field of an hour of the clock (1..=12, or 0..=23 on a 24-hour clock).
fn should_switch_focus_to_minute(
    event: &KeyEvent,
    hour_state: &TextFieldState,
    time_picker_state: &dyn TimePickerState,
) -> bool {
    // Zero == 48, Nine == 57
    let is_digit = (48..=57).contains(&event.utf16_code_point);
    let text = hour_state.text();
    let is_cursor_at_end = utf16_index(&text, hour_state.selection().start) == 2 && utf16_len(&text) == 2;
    let is_valid_hour = kotlin_to_int_or_null(&text).is_some_and(|it| {
        (time_picker_state.is24hour() && (0..=23).contains(&it))
            || (!time_picker_state.is24hour() && (1..=12).contains(&it))
    });

    is_digit && is_cursor_at_end && is_valid_hour
}

/// The time input (Compose's private `TimeInputImpl`): the hour and minute fields left to right whatever the layout
/// direction, a colon between them; beside them a side column of the AM/PM toggle and `toggle` where there is one,
/// else on a 12-hour clock the AM/PM toggle. What the fields hold is remembered (saved) apart from the state, filtered
/// by [`TimeInputTransformation`]s, and set again from the state when its time changes not by typing (the caret
/// before it). `shapes` given, the vibrant one: larger fields (taller with a side column), the display large style.
#[kompozable]
pub(super) fn TimeInputImpl(
    modifier: Modifier,
    colors: TimeInputColors,
    time_picker_state: Rc<dyn TimePickerState>,
    shapes: Option<TimePickerShapes>,
    toggle: Option<Rc<dyn Fn()>>,
) {
    let locale = default_locale();
    let hour_text_value: Rc<dyn Fn() -> String> = {
        let (state, locale) = (time_picker_state.clone(), locale.clone());
        Rc::new(move || {
            let hour = if state.is_hour_input_valid() { hour_for_display(&*state) } else { state.hour_input() };
            to_local_string_min(hour, 2, &locale)
        })
    };
    let minute_text_value: Rc<dyn Fn() -> String> = {
        let state = time_picker_state.clone();
        Rc::new(move || {
            let minute = if state.is_minute_input_valid() { state.minute() } else { state.minute_input() };
            to_local_string_min(minute, 2, &locale)
        })
    };

    let hour_state = remember_text_field_state(hour_text_value(), TextRange::Zero);
    let minute_state = remember_text_field_state(minute_text_value(), TextRange::Zero);

    let hour_user_override: UserOverride = remember(|| Rc::new(Cell::new(None)));
    let minute_user_override: UserOverride = remember(|| Rc::new(Cell::new(None)));

    // This is for manual overrides of the hour field
    {
        let (user_override, field) = (hour_user_override.clone(), hour_state.clone());
        LaunchedEffect(time_picker_state.hour(), async move {
            if user_override.get() == Some(true) {
                let text = hour_text_value();
                if field.text() != text {
                    field.edit(|b| {
                        let length = b.length();
                        b.replace(0, length, &text);
                        b.place_cursor_before_char_at(0);
                    });
                }
            }
            user_override.set(Some(true));
        });
    }
    // This is for manual overrides of the minute field
    {
        let (user_override, field) = (minute_user_override.clone(), minute_state.clone());
        LaunchedEffect(time_picker_state.minute(), async move {
            if user_override.get() == Some(true) {
                let text = minute_text_value();
                if field.text() != text {
                    field.edit(|b| {
                        let length = b.length();
                        b.replace(0, length, &text);
                        b.place_cursor_before_char_at(0);
                    });
                }
            }
            user_override.set(Some(true));
        });
    }

    let has_side_control_column = toggle.is_some();
    let field_height = if has_side_control_column { UncontainedTimeFieldHeight } else { VibrantTimeFieldHeight };

    Row(
        modifier = modifier.semantics(|s| s.set_is_traversal_group(true)),
        vertical_alignment = Alignment::Top,
        content = move || {
            let text_style = named_args!(
                or_vibrant(
                    &shapes,
                    TimeInputTokens::TimeFieldLabelTextFont.value(),
                    TypographyKeyTokens::DisplayLarge.value(),
                )
                .copy(text_align = TextAlign::Center, color = colors.time_selector_content_color_for(true))
            );

            let a11y_services_enabled = remember_accessibility_service_state().value();
            let error_handler = remember_time_input_error_handler(a11y_services_enabled);

            let transformation_key = |user_override: &UserOverride| {
                (
                    Rc::as_ptr(&time_picker_state) as *const () as usize,
                    Rc::as_ptr(user_override) as usize,
                    a11y_services_enabled,
                    Rc::as_ptr(&error_handler) as *const () as usize,
                )
            };
            let hour_input_transformation = {
                let (state, user_override, errors) =
                    (time_picker_state.clone(), hour_user_override.clone(), error_handler.clone());
                remember_keyed(transformation_key(&hour_user_override), move || {
                    InputTransformation::of(TimeInputTransformation {
                        time_picker_selection: TimePickerSelectionMode::Hour,
                        time_picker_state: state,
                        user_override,
                        a11y_services_enabled,
                        error_handler: errors,
                    })
                })
            };
            let minute_input_transformation = {
                let (state, user_override, errors) =
                    (time_picker_state.clone(), minute_user_override.clone(), error_handler.clone());
                remember_keyed(transformation_key(&minute_user_override), move || {
                    InputTransformation::of(TimeInputTransformation {
                        time_picker_selection: TimePickerSelectionMode::Minute,
                        time_picker_state: state,
                        user_override,
                        a11y_services_enabled,
                        error_handler: errors,
                    })
                })
            };

            {
                let (state, shapes, hour_state, minute_state) =
                    (time_picker_state.clone(), shapes.clone(), hour_state.clone(), minute_state.clone());
                KompozitionLocalProvider(
                    &[
                        LocalTextStyle.provides(text_style),
                        // Always display the time input text field from left to right.
                        LocalLayoutDirection.provides(LayoutDirection::Ltr),
                    ],
                    move || {
                        let (state, shapes, hour_state, minute_state) =
                            (state.clone(), shapes.clone(), hour_state.clone(), minute_state.clone());
                        let (hour_input_transformation, minute_input_transformation) =
                            (hour_input_transformation.clone(), minute_input_transformation.clone());
                        Row(content = move || {
                            let (switch_state, switch_field) = (state.clone(), hour_state.clone());
                            let next_state = state.clone();
                            TimePickerTextField(
                                Modifier.on_key_event(move |event: &KeyEvent| {
                                    let switch_focus =
                                        should_switch_focus_to_minute(event, &switch_field, &*switch_state);

                                    if switch_focus && switch_state.is_hour_input_valid() {
                                        switch_state.set_selection(TimePickerSelectionMode::Minute);
                                    }

                                    false
                                }),
                                hour_state.clone(),
                                state.clone(),
                                TimePickerSelectionMode::Hour,
                                KeyboardOptions(ime_action = ImeAction::Next, keyboard_type = KeyboardType::Number),
                                Some(Rc::new(move |_: &dyn Fn()| {
                                    if next_state.is_hour_input_valid() {
                                        next_state.set_selection(TimePickerSelectionMode::Minute);
                                    }
                                })),
                                Some(hour_input_transformation.clone()),
                                colors,
                                shapes.clone(),
                                field_height,
                            );
                            DisplaySeparator(Modifier.size_wh(
                                or_vibrant(&shapes, DisplaySeparatorWidth, VibrantSeparatorWidth),
                                or_vibrant(&shapes, TimeInputTokens::PeriodSelectorContainerHeight, field_height),
                            ));
                            TimePickerTextField(
                                Modifier,
                                minute_state.clone(),
                                state.clone(),
                                TimePickerSelectionMode::Minute,
                                KeyboardOptions(ime_action = ImeAction::Done, keyboard_type = KeyboardType::Number),
                                None,
                                Some(minute_input_transformation.clone()),
                                colors,
                                shapes.clone(),
                                field_height,
                            );
                        });
                    },
                );
            }

            let start_padding = if KompozMaterial3Flags::is_updated_timepicker_toggle_enabled() {
                PeriodTogglePaddingSmall
            } else {
                PeriodTogglePaddingOld
            };

            if let Some(toggle) = &toggle {
                SideControlColumn(
                    Modifier
                        .padding_sides(start = or_vibrant(&shapes, start_padding, PeriodTogglePaddingSmall))
                        .height(UncontainedToggleHeight),
                    time_picker_state.clone(),
                    None,
                    colors,
                    shapes.clone(),
                    Some(toggle.clone()),
                );
            } else if !time_picker_state.is24hour() {
                let (state, shapes) = (time_picker_state.clone(), shapes.clone());
                Box(
                    modifier =
                        Modifier.padding_sides(start = or_vibrant(&shapes, start_padding, VibrantPeriodTogglePadding)),
                    content = move || {
                        VerticalPeriodToggle(
                            Modifier.size_wh(
                                or_vibrant(
                                    &shapes,
                                    TimeInputTokens::PeriodSelectorContainerWidth,
                                    VibrantPeriodToggleWidth,
                                ),
                                or_vibrant(
                                    &shapes,
                                    TimeInputTokens::PeriodSelectorContainerHeight,
                                    VibrantPeriodToggleHeight,
                                ),
                            ),
                            state.clone(),
                            None,
                            colors,
                            shapes.clone(),
                        );
                    },
                );
            }
        },
    );
}

/// What a time input's field takes (Compose's private `TimeInputTransformation`, 1.6's input transformation in
/// place of the value callback): an emptied field sets the hour to 0 (12 in a 12-hour clock's afternoon) or the
/// minute to 0; what isn't all digits is refused; a digit typed into a full field (the caret collapsed) replaces the
/// digit after the caret (at its start the second, at its end the first; in its middle the two around it), keeping
/// two; more than two digits, or a number over 99, is refused as an error (`error_handler`). The number is what is
/// typed for the hour (as a 12-hour clock's half of the day says) or the minute; the time picker's own change is
/// told by `user_override` (false) where it sets another valid time. A whole hour typed (two digits, or on a 12-hour
/// clock a digit from 2) moves on to the minute unless an accessibility service is on or the hour is wrong.
struct TimeInputTransformation {
    time_picker_selection: TimePickerSelectionMode,
    time_picker_state: Rc<dyn TimePickerState>,
    user_override: UserOverride,
    a11y_services_enabled: bool,
    error_handler: Rc<dyn TimeInputErrorHandler>,
}

impl TransformInput for TimeInputTransformation {
    fn transform_input(&self, buffer: &mut TextFieldBuffer) {
        let state = &*self.time_picker_state;
        let text = buffer.as_char_sequence().to_string();
        // (Kotlin's lengths and indices: UTF-16 units)
        let length = utf16_len(&text);
        if length == 0 {
            if self.time_picker_selection == TimePickerSelectionMode::Hour {
                let target = if state.is_pm() && !state.is24hour() { 12 } else { 0 };
                if state.hour() != target {
                    self.user_override.set(Some(false));
                }
                state.set_hour_input(target);
            } else {
                if state.minute() != 0 {
                    self.user_override.set(Some(false));
                }
                state.set_minute_input(0);
            }
            return;
        }

        if !text.chars().all(is_kotlin_digit) {
            buffer.revert_all_changes();
            return;
        }

        let original_text = buffer.original_text().to_string();
        let original_selection = buffer.original_selection();
        let original_selection_length = utf16_index(&original_text, original_selection.max())
            - utf16_index(&original_text, original_selection.min());
        let has_inserted_text =
            length as i64 - (utf16_len(&original_text) as i64 - original_selection_length as i64) > 0;
        let is_replacing_two_digits = original_selection.collapsed() && utf16_len(&original_text) == 2 && length == 3;
        if is_replacing_two_digits {
            let selection_start = utf16_index(&text, buffer.selection().start);
            // (the deletions by UTF-16 index: the buffer's are bytes)
            let at = |index: usize| byte_offset(&text, index);
            if selection_start == 1 {
                buffer.delete(at(1), at(3));
            } else if selection_start == 3 {
                buffer.delete(at(0), at(2));
            } else if selection_start == 2 {
                buffer.delete(at(2), at(3));
                buffer.delete(at(0), at(1));
            }
        }
        let text = buffer.as_char_sequence().to_string();
        if utf16_len(&text) > 2 {
            buffer.revert_all_changes();
            self.error_handler.on_error();
            return;
        }

        let new_value = match kotlin_to_int_or_null(&text) {
            Some(value) if value <= MaxValueForTextField => value,
            _ => {
                buffer.revert_all_changes();
                self.error_handler.on_error();
                return;
            }
        };

        if self.time_picker_selection == TimePickerSelectionMode::Hour {
            let target = if state.is24hour() {
                new_value
            } else if new_value == 12 {
                if state.is_pm() { 12 } else { 0 }
            } else if state.is_pm() {
                new_value + 12
            } else {
                new_value
            };
            if is_valid_hour(state, target) && state.hour() != target {
                self.user_override.set(Some(false));
            }
            state.set_hour_input(target);
            let is_typed_two_digits = utf16_len(&text) == 2;
            let is_typing_new_digit = has_inserted_text;
            let is_12_hour_auto_advance_digit = !state.is24hour() && (2..=9).contains(&new_value);

            let should_auto_advance = (is_typed_two_digits || (is_typing_new_digit && is_12_hour_auto_advance_digit))
                && !self.a11y_services_enabled
                && state.is_hour_input_valid();

            if should_auto_advance {
                state.set_selection(TimePickerSelectionMode::Minute);
            }
        } else {
            if (0..=MaxMinuteValue).contains(&new_value) && state.minute() != new_value {
                self.user_override.set(Some(false));
            }
            state.set_minute_input(new_value);
        }
    }
}

/// Whether `c` is a decimal digit of any script (Kotlin's `Char.isDigit()`: Unicode's `Nd`).
pub(crate) fn is_kotlin_digit(c: char) -> bool {
    kotlin_digit_value(c).is_some()
}

/// The value of a decimal digit of any script (Java's `Character.digit(c, 10)`): Unicode's `Nd` digits come in runs
/// of ten from their zero, so its offset in its run.
fn kotlin_digit_value(c: char) -> Option<u32> {
    use icu_properties::CodePointMapData;
    use icu_properties::props::GeneralCategory;
    let categories = CodePointMapData::<GeneralCategory>::new();
    if categories.get(c) != GeneralCategory::DecimalNumber {
        return None;
    }
    let mut start = c as u32;
    while start > 0 && char::from_u32(start - 1).is_some_and(|p| categories.get(p) == GeneralCategory::DecimalNumber) {
        start -= 1;
    }
    Some((c as u32 - start) % 10)
}

/// Kotlin's `String.toIntOrNull()` of a field's text: its decimal digits (any script's) as a number, `None` for no
/// digits, another character or a number past an `i32`.
fn kotlin_to_int_or_null(text: &str) -> Option<i32> {
    if text.is_empty() {
        return None;
    }
    text.chars().try_fold(0_i32, |value, c| value.checked_mul(10)?.checked_add(kotlin_digit_value(c)? as i32))
}

/// `text`'s length in UTF-16 units (Kotlin's `String.length`).
pub(crate) fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// A byte offset into `text` as an index in UTF-16 units (Kotlin's string indices).
pub(crate) fn utf16_index(text: &str, byte_offset: usize) -> usize {
    text.get(..byte_offset.min(text.len())).map_or(0, utf16_len)
}

/// The byte offset of a UTF-16 index into `text` (its end past it).
pub(crate) fn byte_offset(text: &str, utf16_index: usize) -> usize {
    let mut units = 0;
    for (offset, c) in text.char_indices() {
        if units >= utf16_index {
            return offset;
        }
        units += c.len_utf16();
    }
    text.len()
}

/// What a field takes, or what is wrong with what was typed (Compose's private `SupportingText`): "Hour" or
/// "Minute" (no semantics), or the error ("Hour must be 1–12", "Hour must be 0–23", "Minute must be 0–59") in the
/// error color, said politely as it shows; two lines.
#[kompozable]
fn SupportingText(
    modifier: Modifier,
    selection: TimePickerSelectionMode,
    time_picker_state: Rc<dyn TimePickerState>,
    is_valid: bool,
) {
    let res_id = if is_valid && selection == TimePickerSelectionMode::Hour {
        Strings::TimePickerHour
    } else if is_valid {
        Strings::TimePickerMinute
    } else if selection == TimePickerSelectionMode::Hour && time_picker_state.is24hour() {
        Strings::TimePicker24HourError
    } else if selection == TimePickerSelectionMode::Hour {
        Strings::TimePickerHourError
    } else {
        Strings::TimePickerMinuteError
    };

    let text = get_string(res_id);

    let color = if !is_valid {
        MaterialTheme::color_scheme().error
    } else {
        TimeInputTokens::TimeFieldSupportingTextColor.value()
    };

    let modifier = modifier.padding_sides(top = SupportLabelTop);
    Text(
        text,
        modifier = if is_valid {
            modifier.clear_and_set_semantics(|_| {})
        } else {
            modifier.semantics(|s| s.set_live_region(LiveRegionMode::Polite))
        },
        color = color,
        min_lines = 2,
        style = TimeInputTokens::TimeFieldSupportingTextFont.value(),
    );
}

/// A time input's field (Compose's private `TimePickerTextField`): while `selection` isn't being picked, its value's
/// box ([`TimeSelector`]: a click picks it); while it is, an outlined text field of `text_field_state` filtered by
/// `input_transformation`, of two digits, taking the focus, described "for hour" or "for minutes", in the error
/// colors while what is typed is wrong (its cursor the primary color's, a vibrant one's the selected text's); under
/// it what it takes ([`SupportingText`]; a vibrant field's only when it is wrong). A vibrant field is 100 dp by
/// `vibrant_height` in `shapes`' time field shape. The text field stays composed (measured as nothing) while the box
/// shows, which keeps its focus handling right.
#[kompozable]
// (the outlined field's decoration box Material deprecated for `decorator`: Compose's time picker still draws
// its fields with it)
#[allow(clippy::too_many_arguments, deprecated)]
fn TimePickerTextField(
    modifier: Modifier,
    text_field_state: TextFieldState,
    time_picker_state: Rc<dyn TimePickerState>,
    selection: TimePickerSelectionMode,
    keyboard_options: KeyboardOptions,
    on_keyboard_action: Option<Rc<dyn KeyboardActionHandler>>,
    input_transformation: Option<InputTransformation>,
    colors: TimeInputColors,
    shapes: Option<TimePickerShapes>,
    vibrant_height: Dp,
) {
    let focus_requester = remember(FocusRequester::new);
    let text_field_colors = colors.time_text_field_colors;
    let selected = selection == time_picker_state.selection();
    let is_valid = if selection == TimePickerSelectionMode::Hour {
        time_picker_state.is_hour_input_valid()
    } else {
        time_picker_state.is_minute_input_valid()
    };
    let text_color =
        if is_valid { colors.time_selector_content_color_for(selected) } else { MaterialTheme::color_scheme().error };

    let size = or_vibrant(
        &shapes,
        Modifier.size_wh(TimeInputTokens::TimeFieldContainerWidth, TimeInputTokens::TimeFieldContainerHeight),
        Modifier.size_wh(VibrantTimeFieldWidth, vibrant_height),
    );

    {
        let (state, focus_requester) = (time_picker_state.clone(), focus_requester.clone());
        Column(
            modifier = modifier.width_intrinsic(IntrinsicSize::Min),
            content = move || {
                if !selected {
                    let selector_value = if selection == TimePickerSelectionMode::Hour {
                        if state.is_hour_input_valid() { hour_for_display(&*state) } else { state.hour_input() }
                    } else {
                        state.minute_input()
                    };
                    TimeSelector(
                        size.clone(),
                        selector_value,
                        state.clone(),
                        selection,
                        colors,
                        is_valid,
                        shapes.clone(),
                        Rc::new(|| {}),
                    );
                }

                let content_description = get_string(if selection == TimePickerSelectionMode::Minute {
                    Strings::TimePickerMinuteTextField
                } else {
                    Strings::TimePickerHourTextField
                });
                let interaction_source = remember(MutableInteractionSource::new);

                let cursor_color = or_vibrant(
                    &shapes,
                    MaterialTheme::color_scheme().primary,
                    colors.time_selector_content_color_for(true),
                );
                let text_style = named_args!(LocalTextStyle.current().copy(color = text_color));
                let field_shape = match &shapes {
                    Some(shapes) => shapes.time_field_shape.clone(),
                    None => TimeInputTokens::TimeFieldContainerShape.value(),
                };
                let (field_state, focus_requester, size) =
                    (text_field_state.clone(), focus_requester.clone(), size.clone());
                let (keyboard_options, on_keyboard_action, input_transformation) =
                    (keyboard_options.clone(), on_keyboard_action.clone(), input_transformation.clone());
                Box(
                    modifier = Modifier.visible(selected),
                    content = move || {
                        let source = interaction_source.as_interaction_source();
                        let decorator_state = field_state.clone();
                        let field_shape = field_shape.clone();
                        let decorator: Rc<dyn TextFieldDecorator> = Rc::new(move |inner_text_field: &dyn Fn()| {
                            let (container_source, container_shape) = (source.clone(), field_shape.clone());
                            let container: Rc<dyn Fn()> = Rc::new(move || {
                                named_args!(OutlinedTextFieldDefaults.Container(
                                    true,
                                    !is_valid,
                                    container_source.clone(),
                                    colors = text_field_colors,
                                    shape = container_shape.clone(),
                                    focused_border_thickness = Dp(2.0),
                                    unfocused_border_thickness = Dp(1.0),
                                ));
                            });
                            named_args!(OutlinedTextFieldDefaults.DecorationBox(
                                &decorator_state.text(),
                                inner_text_field,
                                true,
                                true,
                                VisualTransformation::None,
                                source.clone(),
                                is_error = !is_valid,
                                colors = text_field_colors,
                                content_padding = PaddingValues::all(Dp(0.0)),
                                container = Some(container),
                            ));
                        });
                        let description = content_description.clone();
                        BasicTextField(
                            field_state.clone(),
                            input_transformation = input_transformation.clone(),
                            modifier =
                                Modifier.focus_requester(&focus_requester).then(size.clone()).semantics(move |s| {
                                    s.set_content_description(description.clone());
                                    s.set_max_text_length(2);
                                }),
                            interaction_source = Some(interaction_source.clone()),
                            keyboard_options = keyboard_options.clone(),
                            on_keyboard_action = on_keyboard_action.clone(),
                            line_limits = TextFieldLineLimits::SingleLine,
                            text_style = text_style.clone(),
                            enabled = true,
                            cursor_brush = Brush::vertical_gradient_stops(
                                &[
                                    (0.00, Color::Transparent),
                                    (0.10, Color::Transparent),
                                    (0.10, cursor_color),
                                    (0.90, cursor_color),
                                    (0.90, Color::Transparent),
                                    (1.00, Color::Transparent),
                                ],
                                0.0,
                                f32::INFINITY,
                                TileMode::Clamp,
                            ),
                            decorator = Some(decorator),
                        );
                    },
                );

                if shapes.is_none() || !is_valid {
                    SupportingText(Modifier.fill_max_width(), selection, state.clone(), is_valid);
                }
            },
        );
    }

    let effect_state = time_picker_state.clone();
    LaunchedEffect(time_picker_state.selection(), async move {
        if effect_state.selection() == selection {
            focus_requester.request_focus();
        }
    });
}

/// What a time input does when what is typed is wrong (Compose's internal interface `TimeInputErrorHandler`).
pub(crate) trait TimeInputErrorHandler {
    fn on_error(&self);
}

/// The time input's error handler (Compose's internal `rememberTimeInputErrorHandler`; Compose for desktop's actual):
/// a reject haptic feedback, whether touch exploration is on or not.
#[kompozable]
pub(crate) fn remember_time_input_error_handler(is_touch_exploration_enabled: bool) -> Rc<dyn TimeInputErrorHandler> {
    // (Compose for desktop's actual doesn't read it)
    let _ = is_touch_exploration_enabled;
    let haptics = LocalHapticFeedback.current();
    remember_keyed(haptics.clone(), move || {
        Rc::new(TimeInputErrorHandlerImpl { haptics }) as Rc<dyn TimeInputErrorHandler>
    })
}

/// Compose for desktop's private `TimeInputErrorHandlerImpl`: a reject haptic feedback.
struct TimeInputErrorHandlerImpl {
    haptics: HapticFeedback,
}

impl TimeInputErrorHandler for TimeInputErrorHandlerImpl {
    fn on_error(&self) {
        self.haptics.perform_haptic_feedback(HapticFeedbackType::Reject);
    }
}
