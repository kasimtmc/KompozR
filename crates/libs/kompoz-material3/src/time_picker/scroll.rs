//! The scroll input ([`TimeScroll`]'s): two wheels of numbers scrolled to the time.
//!
//! Translated from Jetpack Compose's `androidx/compose/material3/TimePicker.kt` (Copyright 2023 The Android Open Source
//! Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see NOTICE).

use super::*;

/// The scroll input (Compose's private `TimeScrollImpl`): two [`ScrollFieldImpl`]s 100 dp wide left to right
/// whatever the layout direction, the hours (1..=12 in a 12-hour clock's order, or 0..=23) and the minutes, a colon
/// between them; beside them a side column of the AM/PM toggle and `toggle` where there is one (taller wheels of
/// taller items), else on a 12-hour clock the AM/PM toggle. Each wheel's settled option sets the state's hour (in the
/// half of the day it is in) or minute, and the state's time set elsewhere scrolls them there (the minutes' unless
/// they are scrolling).
#[kompozable]
pub(super) fn TimeScrollImpl(
    modifier: Modifier,
    colors: TimePickerColors,
    state: Rc<dyn TimePickerState>,
    shapes: Option<TimePickerShapes>,
    toggle: Option<Rc<dyn Fn()>>,
) {
    // A 12-hour clock's wheel holds 1..=12: option 0 is one o'clock, 11 twelve.
    let hour_index = |state: &dyn TimePickerState| {
        if state.is24hour() {
            state.hour()
        } else {
            match state.hour() % 12 {
                0 => 11,
                it => it - 1,
            }
        }
    };
    let hour_state = remember_scroll_field_state(if state.is24hour() { 24 } else { 12 }, index = hour_index(&*state));
    let minute_state = remember_scroll_field_state(60, index = state.minute());

    {
        let (state, field) = (state.clone(), hour_state.clone());
        LaunchedEffect(hour_state.selected_option(), async move {
            let selected_option = field.selected_option();
            let new_hour = if state.is24hour() {
                selected_option
            } else {
                let base = (selected_option + 1) % 12;
                let am_pm_offset = if state.is_pm() { 12 } else { 0 };

                base + am_pm_offset
            };
            state.set_hour(new_hour);
        });
    }

    {
        let (state, field) = (state.clone(), minute_state.clone());
        LaunchedEffect(minute_state.selected_option(), async move { state.set_minute(field.selected_option()) });
    }

    {
        let (state, field) = (state.clone(), hour_state.clone());
        LaunchedEffect(state.hour(), async move {
            let target_index = hour_index(&*state);
            field.scroll_to_option(target_index).await;
        });
    }

    {
        let (state, field) = (state.clone(), minute_state.clone());
        LaunchedEffect(state.minute(), async move {
            if field.selected_option() != state.minute() && !field.is_scroll_in_progress() {
                field.scroll_to_option(state.minute()).await;
            }
        });
    }

    let has_side_control_column = toggle.is_some();
    let field_height = if has_side_control_column { UncontainedTimeFieldHeight } else { VibrantTimeFieldHeight };

    // The side column's wheels are taller: their items too, the selected one centered.
    let item_height =
        if has_side_control_column { UncontainedScrollFieldItemHeight } else { ScrollFieldDefaults::ItemHeight };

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
            // (Compose remembers the error handler here too, unused: kept for the same slots)
            remember_time_input_error_handler(a11y_services_enabled);
            let hour_selection_description = get_string(Strings::TimePickerHourSelection);
            let minute_selection_description = get_string(Strings::TimePickerMinuteSelection);
            let hour_suffix = get_string(if state.is24hour() {
                Strings::TimePicker24HourSuffix
            } else {
                Strings::TimePickerHourSuffix
            });
            let minute_suffix = get_string(Strings::TimePickerMinuteSuffix);

            {
                let (state, shapes, hour_state, minute_state) =
                    (state.clone(), shapes.clone(), hour_state.clone(), minute_state.clone());
                KompozitionLocalProvider(
                    &[
                        LocalTextStyle.provides(text_style),
                        // Always display the time input text field from left to right.
                        LocalLayoutDirection.provides(LayoutDirection::Ltr),
                    ],
                    move || {
                        let is_24_hour = state.is24hour();
                        let hour_suffix = hour_suffix.clone();
                        ScrollFieldImpl(
                            hour_state.clone(),
                            Some(hour_selection_description.clone()),
                            Modifier.size_wh(Dp(100.0), field_height),
                            true,
                            ScrollFieldDefaults.colors(),
                            Rc::new(move |index: i32| {
                                format_string(&hour_suffix, &[&if is_24_hour { index } else { index + 1 }])
                            }),
                            item_height,
                            None,
                            Some(Rc::new(move |index: i32, selected: bool, enabled: bool| {
                                ScrollFieldDefaults.Item(
                                    if is_24_hour { index } else { index + 1 },
                                    selected,
                                    enabled = enabled,
                                );
                            })),
                        );

                        DisplaySeparator(Modifier.size_wh(
                            or_vibrant(&shapes, DisplaySeparatorWidth, VibrantSeparatorWidth),
                            or_vibrant(&shapes, TimeInputTokens::PeriodSelectorContainerHeight, field_height),
                        ));

                        let minute_suffix = minute_suffix.clone();
                        ScrollFieldImpl(
                            minute_state.clone(),
                            Some(minute_selection_description.clone()),
                            Modifier.size_wh(Dp(100.0), field_height),
                            true,
                            ScrollFieldDefaults.colors(),
                            Rc::new(move |index: i32| format_string(&minute_suffix, &[&index])),
                            item_height,
                            None,
                            None,
                        );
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
                    state.clone(),
                    None,
                    colors.to_time_input_colors(),
                    shapes.clone(),
                    Some(toggle.clone()),
                );
            } else if !state.is24hour() {
                let (state, shapes) = (state.clone(), shapes.clone());
                let colors = colors.to_time_input_colors();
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
