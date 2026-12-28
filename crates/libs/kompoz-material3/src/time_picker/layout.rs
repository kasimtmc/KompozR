//! The clock dial picker's layouts: vertical and horizontal, the clock display above or beside the dial, the AM/PM
//! period toggles, the side controls and the hour and minute selectors.
//!
//! Closely adapted, in whole or in part, from Jetpack Compose's `androidx/compose/material3/TimePicker.kt` (Copyright
//! 2023 The Android Open Source Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see
//! NOTICE).

use super::*;

/// Compose's private `TimePickerShapes?.orVibrant(default, vibrant)`: `vibrant` for a vibrant picker (one given
/// shapes), else `default`.
pub(super) fn or_vibrant<T>(shapes: &Option<TimePickerShapes>, default: T, vibrant: T) -> T {
    if shapes.is_none() { default } else { vibrant }
}

/// The display above the dial (Compose's internal `VerticalTimePicker`), a traversal group; a vibrant one 12 dp above
/// the dial with no margin under it.
#[kompozable]
pub(crate) fn VerticalTimePicker(
    state: Rc<AnalogTimePickerState>,
    modifier: Modifier,
    colors: TimePickerColors,
    auto_switch_to_minute: bool,
    shapes: Option<TimePickerShapes>,
) {
    Column(
        modifier = modifier.semantics(|s| s.set_is_traversal_group(true)),
        horizontal_alignment = Alignment::CenterHorizontally,
        content = move || {
            VerticalClockDisplay(state.clone(), colors, shapes.clone());
            Spacer(Modifier.height(or_vibrant(&shapes, ClockDisplayBottomMargin, VibrantVerticalTimePickerGap)));
            ClockFace(
                Modifier.size(TimePickerTokens::ClockDialContainerSize),
                state.clone(),
                colors,
                auto_switch_to_minute,
            );
            Spacer(Modifier.height(or_vibrant(&shapes, ClockFaceBottomMargin, Dp(0.0))));
        },
    );
}

/// The display beside the dial (Compose's internal `HorizontalTimePicker`), a traversal group; the dial as large as
/// the height lets it be ([`ClockFaceSizeModifier`]), a vibrant one its full size 52 dp from the display.
#[kompozable]
pub(crate) fn HorizontalTimePicker(
    state: Rc<AnalogTimePickerState>,
    modifier: Modifier,
    colors: TimePickerColors,
    auto_switch_to_minute: bool,
    shapes: Option<TimePickerShapes>,
) {
    Row(
        modifier = modifier.semantics(|s| s.set_is_traversal_group(true)),
        vertical_alignment = Alignment::CenterVertically,
        content = move || {
            HorizontalClockDisplay(state.clone(), colors, shapes.clone());
            Spacer(Modifier.width(or_vibrant(&shapes, ClockDisplayBottomMargin, VibrantHorizontalTimePickerGap)));
            ClockFace(
                if shapes.is_some() {
                    Modifier.size(TimePickerTokens::ClockDialContainerSize)
                } else {
                    Modifier.then_element(ClockFaceSizeModifier)
                },
                state.clone(),
                colors,
                auto_switch_to_minute,
            );
        },
    );
}

/// The display beside the dial (Compose's private `HorizontalClockDisplay`): the hour and minute, on a 12-hour clock
/// the AM/PM toggle 16 dp under them (40 dp tall in a vibrant picker).
#[kompozable]
fn HorizontalClockDisplay(
    state: Rc<AnalogTimePickerState>,
    colors: TimePickerColors,
    shapes: Option<TimePickerShapes>,
) {
    Column(
        vertical_arrangement = Arrangement::Center,
        content = move || {
            ClockDisplayNumbers(state.clone(), colors, shapes.clone());
            if !state.is24hour() {
                let (state, shapes) = (state.clone(), shapes.clone());
                Box(
                    modifier = Modifier.padding_sides(top = VibrantPeriodToggleLargePadding),
                    content = move || {
                        HorizontalPeriodToggle(
                            Modifier.size_wh(
                                TimePickerTokens::PeriodSelectorHorizontalContainerWidth,
                                or_vibrant(
                                    &shapes,
                                    TimePickerTokens::PeriodSelectorHorizontalContainerHeight,
                                    VibrantPeriodToggleHorizontalHeight,
                                ),
                            ),
                            state.clone(),
                            Some(state.clone()),
                            colors.to_time_input_colors(),
                            shapes.clone(),
                        );
                    },
                );
            }
        },
    );
}

/// The display above the dial (Compose's private `VerticalClockDisplay`): the hour and minute, on a 12-hour clock the
/// AM/PM toggle beside them (4 dp off with the updated toggle, 12 dp without; 16 dp in a vibrant picker).
#[kompozable]
fn VerticalClockDisplay(state: Rc<AnalogTimePickerState>, colors: TimePickerColors, shapes: Option<TimePickerShapes>) {
    let start_padding = if KompozMaterial3Flags::is_updated_timepicker_toggle_enabled() {
        PeriodTogglePaddingSmall
    } else {
        PeriodTogglePaddingOld
    };

    Row(
        horizontal_arrangement = Arrangement::Center,
        content = move || {
            ClockDisplayNumbers(state.clone(), colors, shapes.clone());
            if !state.is24hour() {
                let (state, shapes) = (state.clone(), shapes.clone());
                Box(
                    modifier = Modifier
                        .padding_sides(start = or_vibrant(&shapes, start_padding, VibrantPeriodToggleLargePadding)),
                    content = move || {
                        VerticalPeriodToggle(
                            Modifier.size_wh(
                                or_vibrant(
                                    &shapes,
                                    TimePickerTokens::PeriodSelectorVerticalContainerWidth,
                                    VibrantPeriodToggleWidth,
                                ),
                                or_vibrant(
                                    &shapes,
                                    TimePickerTokens::PeriodSelectorVerticalContainerHeight,
                                    VibrantPeriodToggleHeight,
                                ),
                            ),
                            state.clone(),
                            Some(state.clone()),
                            colors.to_time_input_colors(),
                            shapes.clone(),
                        );
                    },
                );
            }
        },
    );
}

/// The hour and minute boxes, a colon between them, left to right whatever the layout direction (Compose's private
/// `ClockDisplayNumbers`): the vibrant ones 100 dp wide (132 dp on a 24-hour clock's display above the dial). Their
/// focus requesters are the dial state's (the keyboard moves the focus to them); a box taking the focus makes the
/// dial's numbers unfocusable, activating one makes them focusable again (the minute box's down then the dial).
#[kompozable]
fn ClockDisplayNumbers(state: Rc<AnalogTimePickerState>, colors: TimePickerColors, shapes: Option<TimePickerShapes>) {
    let is_portrait = default_time_picker_layout_type() == TimePickerLayoutType::Vertical;

    let vibrant_selector_width =
        if is_portrait && state.is24hour() { VibrantTimeFieldWidthPortrait } else { VibrantTimeFieldWidth };

    let on_activate: Rc<dyn Fn()> = {
        let state = state.clone();
        Rc::new(move || state.set_is_dial_focusable(true))
    };

    KompozitionLocalProvider(
        &[
            LocalTextStyle.provides(TimePickerTokens::TimeSelectorLabelTextFont.value()),
            // Always display the TimeSelectors from left to right.
            LocalLayoutDirection.provides(LayoutDirection::Ltr),
        ],
        move || {
            let (state, shapes, on_activate) = (state.clone(), shapes.clone(), on_activate.clone());
            Row(content = move || {
                let input_colors = colors.to_time_input_colors();
                let size = Modifier.size_wh(
                    or_vibrant(&shapes, TimePickerTokens::TimeSelectorContainerWidth, vibrant_selector_width),
                    or_vibrant(&shapes, TimePickerTokens::TimeSelectorContainerHeight, VibrantTimeFieldHeight),
                );
                let hour_focus = state.clone();
                TimeSelector(
                    size.clone()
                        .on_focus_changed(move |focus_state| {
                            if focus_state.is_focused() {
                                hour_focus.set_is_dial_focusable(false);
                            }
                        })
                        .focus_requester(&state.hour_node_focus_requester),
                    hour_for_display(&*state),
                    state.clone(),
                    TimePickerSelectionMode::Hour,
                    input_colors,
                    true,
                    shapes.clone(),
                    on_activate.clone(),
                );
                DisplaySeparator(Modifier.size_wh(
                    or_vibrant(&shapes, DisplaySeparatorWidth, VibrantSeparatorWidth),
                    or_vibrant(
                        &shapes,
                        TimePickerTokens::PeriodSelectorVerticalContainerHeight,
                        VibrantTimeFieldHeight,
                    ),
                ));
                let (minute_focus, minute_down) = (state.clone(), state.clone());
                TimeSelector(
                    size.on_focus_changed(move |focus_state| {
                        if focus_state.is_focused() {
                            minute_focus.set_is_dial_focusable(false);
                        }
                    })
                    .focus_properties(move |p| {
                        if minute_down.is_dial_focusable() {
                            p.down = minute_down.dial_focus_requester.clone();
                        }
                    })
                    .focus_requester(&state.minute_node_focus_requester),
                    state.minute(),
                    state.clone(),
                    TimePickerSelectionMode::Minute,
                    input_colors,
                    true,
                    shapes.clone(),
                    on_activate.clone(),
                );
            });
        },
    );
}

/// Whether a period toggle's child is the line between its halves (Compose's `layoutId == "Spacer"`).
fn is_spacer(measurable: &dyn Measurable) -> bool {
    measurable.layout_id().is_some_and(|id| id.is(&"Spacer"))
}

/// Whether the AM/PM toggle is the updated one, two toggle buttons (Compose's `useUpdatedToggle`): with the flag on,
/// or in a vibrant picker.
fn use_updated_toggle(shapes: &Option<TimePickerShapes>) -> bool {
    KompozMaterial3Flags::is_updated_timepicker_toggle_enabled() || or_vibrant(shapes, false, true)
}

/// AM beside PM (Compose's private `HorizontalPeriodToggle`): the updated toggle's halves `gap` apart (4 dp, 16 dp in
/// a vibrant picker), each at most half the width; the old one's each half the width, the line between them over
/// their edge.
#[kompozable]
fn HorizontalPeriodToggle(
    modifier: Modifier,
    state: Rc<dyn TimePickerState>,
    analog: Option<Rc<AnalogTimePickerState>>,
    colors: TimeInputColors,
    shapes: Option<TimePickerShapes>,
) {
    let updated = use_updated_toggle(&shapes);
    let vibrant = shapes.is_some();
    let measure_policy =
        measure_policy(move |scope: &MeasureScope, measurables: &[&dyn Measurable], constraints: Constraints| {
            if updated {
                let gap = if vibrant {
                    scope.round_to_px(VibrantSeparatorWidth)
                } else {
                    scope.round_to_px(PeriodTogglePaddingSmall)
                };
                let items: Vec<_> = measurables
                    .iter()
                    .map(|item| {
                        item.measure(named_args!(constraints.copy(
                            min_width = 0,
                            min_height = 0,
                            max_width = ((constraints.max_width - gap) / 2).max(0),
                        )))
                    })
                    .collect();
                scope.layout(constraints.max_width, constraints.max_height, move |p| {
                    p.place(&items[0], 0, 0);
                    p.place(&items[1], items[0].width() + gap, 0);
                })
            } else {
                let spacer = measurables.iter().copied().find(|m| is_spacer(*m)).expect("the period toggle's spacer");
                let spacer_placeable =
                    spacer.measure(named_args!(constraints.copy(
                        min_width = 0,
                        max_width = scope.round_to_px(TimePickerTokens::PeriodSelectorOutlineWidth)
                    )));

                let items: Vec<_> = measurables
                    .iter()
                    .copied()
                    .filter(|m| !is_spacer(*m))
                    .map(|item| {
                        item.measure(named_args!(
                            constraints.copy(min_width = 0, max_width = constraints.max_width / 2)
                        ))
                    })
                    .collect();

                scope.layout(constraints.max_width, constraints.max_height, move |p| {
                    p.place(&items[0], 0, 0);
                    p.place(&items[1], items[0].width(), 0);
                    p.place(&spacer_placeable, items[0].width() - spacer_placeable.width() / 2, 0);
                })
            }
        });

    let shape = period_toggle_shape(&shapes);
    PeriodToggleImpl(
        modifier,
        state,
        analog,
        colors,
        Rc::new(measure_policy),
        Arc::new(shapes::start(&shape, CornerSize::dp(Dp(0.0)))),
        Arc::new(shapes::end(&shape, CornerSize::dp(Dp(0.0)))),
        shapes,
        None,
    );
}

/// AM above PM (Compose's private `VerticalPeriodToggle`): the updated toggle's halves `gap` apart (4 dp, 8 dp in a
/// vibrant picker), each at most half the height; the old one's each half the height, the line between them over
/// their edge.
#[kompozable]
pub(super) fn VerticalPeriodToggle(
    modifier: Modifier,
    state: Rc<dyn TimePickerState>,
    analog: Option<Rc<AnalogTimePickerState>>,
    colors: TimeInputColors,
    shapes: Option<TimePickerShapes>,
) {
    let updated = use_updated_toggle(&shapes);
    let vibrant = shapes.is_some();
    let measure_policy =
        measure_policy(move |scope: &MeasureScope, measurables: &[&dyn Measurable], constraints: Constraints| {
            if updated {
                let gap = if vibrant {
                    scope.round_to_px(VibrantPeriodTogglePadding)
                } else {
                    scope.round_to_px(PeriodTogglePaddingSmall)
                };
                let items: Vec<_> = measurables
                    .iter()
                    .map(|item| {
                        item.measure(named_args!(constraints.copy(
                            min_width = 0,
                            min_height = 0,
                            max_height = ((constraints.max_height - gap) / 2).max(0),
                        )))
                    })
                    .collect();
                scope.layout(constraints.max_width, constraints.max_height, move |p| {
                    p.place(&items[0], 0, 0);
                    p.place(&items[1], 0, items[0].height() + gap);
                })
            } else {
                let spacer = measurables.iter().copied().find(|m| is_spacer(*m)).expect("the period toggle's spacer");
                let spacer_placeable = spacer.measure(named_args!(constraints.copy(
                    min_height = 0,
                    max_height = scope.round_to_px(TimePickerTokens::PeriodSelectorOutlineWidth)
                )));

                let items: Vec<_> = measurables
                    .iter()
                    .copied()
                    .filter(|m| !is_spacer(*m))
                    .map(|item| {
                        item.measure(named_args!(
                            constraints.copy(min_height = 0, max_height = constraints.max_height / 2)
                        ))
                    })
                    .collect();

                scope.layout(constraints.max_width, constraints.max_height, move |p| {
                    p.place(&items[0], 0, 0);
                    p.place(&items[1], 0, items[0].height());
                    p.place(&spacer_placeable, 0, items[0].height() - spacer_placeable.height() / 2);
                })
            }
        });

    let shape = period_toggle_shape(&shapes);
    PeriodToggleImpl(
        modifier,
        state,
        analog,
        colors,
        Rc::new(measure_policy),
        Arc::new(shapes::top(&shape, CornerSize::dp(Dp(0.0)))),
        Arc::new(shapes::bottom(&shape, CornerSize::dp(Dp(0.0)))),
        shapes,
        None,
    );
}

/// The toggle's shape (Compose's `shapes.orVibrant(PeriodSelectorContainerShape.value, ShapeKeyTokens.CornerFull.value)
/// as CornerBasedShape`): the theme's small corners, full ones in a vibrant picker.
#[track_caller]
fn period_toggle_shape(shapes: &Option<TimePickerShapes>) -> CornerBasedShape {
    let shape =
        or_vibrant(shapes, TimePickerTokens::PeriodSelectorContainerShape.value(), ShapeKeyTokens::CornerFull.value());
    corner_based_shape_of(&*shape).expect("the period selector's shape is a CornerBasedShape")
}

/// The side column (Compose's private `SideControlColumn`): as wide as its widest item (at least 48 dp), each item 48
/// dp tall — AM 4 dp above the top, PM 48 dp under it, `toggle` 56 dp under that (minus the toggle button's 12 dp
/// inset) where all three are; `toggle` alone (a 24-hour clock's) 84 dp down; else the items centered one under the
/// other.
#[kompozable]
pub(super) fn SideControlColumn(
    modifier: Modifier,
    state: Rc<dyn TimePickerState>,
    analog: Option<Rc<AnalogTimePickerState>>,
    colors: TimeInputColors,
    shapes: Option<TimePickerShapes>,
    toggle: Option<Rc<dyn Fn()>>,
) {
    let measure_policy =
        measure_policy(|scope: &MeasureScope, measurables: &[&dyn Measurable], constraints: Constraints| {
            let tap_target_size = scope.round_to_px(MinimumInteractiveSize);
            let item_constraints = named_args!(Constraints(
                min_height = tap_target_size,
                max_height = tap_target_size,
                max_width = constraints.max_width,
            ));
            let items: Vec<_> = measurables.iter().map(|it| it.measure(item_constraints)).collect();
            let max_item_width = items.iter().map(|it| it.width()).max().unwrap_or(0);
            let column_width = max_item_width.max(tap_target_size).clamp(constraints.min_width, constraints.max_width);
            let max_height = constraints.max_height;
            // The buttons' 40 dp are drawn in the middle of their 48 dp: AM's top at the column's, PM's 8 dp under it,
            // the toggle's (a 24 dp icon in its 48 dp) 16 dp under PM.
            let mut visual_y = Dp(0.0);
            let am_y = scope.round_to_px(visual_y - Dp(4.0));
            visual_y = visual_y + Dp(40.0) + Dp(8.0);
            let pm_y = scope.round_to_px(visual_y - Dp(4.0));
            visual_y = visual_y + Dp(40.0) + Dp(16.0);
            let toggle_y = scope.round_to_px(visual_y - Dp(12.0));
            // The toggle alone (a 24-hour clock) where it is with AM and PM.
            let lone_toggle_y = scope.round_to_px(Dp(84.0));
            scope.layout(column_width, max_height, move |p| {
                if items.len() == 3 {
                    p.place(&items[0], (column_width - items[0].width()) / 2, am_y);
                    p.place(&items[1], (column_width - items[1].width()) / 2, pm_y);
                    p.place(&items[2], (column_width - items[2].width()) / 2, toggle_y);
                } else if items.len() == 1 {
                    p.place(&items[0], (column_width - items[0].width()) / 2, lone_toggle_y);
                } else {
                    let total_height = items.len() as i32 * tap_target_size;
                    let mut y = (max_height - total_height) / 2;
                    for it in &items {
                        p.place(it, (column_width - it.width()) / 2, y);
                        y += tap_target_size;
                    }
                }
            })
        });

    PeriodToggleImpl(
        modifier,
        state,
        analog,
        colors,
        Rc::new(measure_policy),
        Arc::new(CircleShape),
        Arc::new(CircleShape),
        shapes,
        toggle,
    );
}

/// What lays a period toggle out (Compose's `MeasurePolicy` parameter of `PeriodToggleImpl`).
type PeriodToggleMeasurePolicy = Rc<dyn Fn(&MeasureScope, &[&dyn Measurable], Constraints) -> MeasureResult>;

/// The AM/PM toggle (Compose's private `PeriodToggleImpl`): a selectable group, a traversal group described "Select
/// AM or PM", laid out by `measure_policy`; a click on the other period takes the hour to its half of the day (unless
/// the hour typed is wrong). The updated one (see [`use_updated_toggle`]): on a 12-hour clock its periods as toggle
/// buttons (the side column's 40 dp ones with `toggle`), the selected one bold, then `toggle`. The old one: outlined,
/// AM (in `start_shape`) and PM (in `end_shape`) text buttons, a line between them. Its taking the focus makes the
/// dial's numbers unfocusable; the focus requester is the dial state's.
#[kompozable]
#[allow(clippy::too_many_arguments)]
fn PeriodToggleImpl(
    modifier: Modifier,
    state: Rc<dyn TimePickerState>,
    analog: Option<Rc<AnalogTimePickerState>>,
    colors: TimeInputColors,
    measure_policy: PeriodToggleMeasurePolicy,
    start_shape: Arc<dyn Shape>,
    end_shape: Arc<dyn Shape>,
    shapes: Option<TimePickerShapes>,
    toggle: Option<Rc<dyn Fn()>>,
) {
    let style = TimePickerTokens::PeriodSelectorLabelTextFont.value();
    let line_height = TextUnit::new(style.line_height.value() / style.font_size.value(), TextUnitType::Em);
    let auto_size = remember_keyed(style.font_size, move || {
        <dyn TextAutoSize>::step_based(PeriodToggleMinFontSize, style.font_size, TextUnit::new(0.25, TextUnitType::Sp))
    });
    let content_description = get_string(Strings::TimePickerPeriodToggle);
    let use_updated_toggle = use_updated_toggle(&shapes);
    let has_side_control_column = toggle.is_some();

    let focus_analog = analog.clone();
    let mut toggle_modifier = modifier
        .on_focus_changed(move |focus_state| {
            if focus_state.is_focused()
                && let Some(analog) = &focus_analog
            {
                analog.set_is_dial_focusable(false);
            }
        })
        .semantics(move |s| {
            s.set_is_traversal_group(true);
            s.set_content_description(content_description.clone());
        })
        .selectable_group();
    if !use_updated_toggle {
        let border_stroke =
            BorderStroke(TimePickerTokens::PeriodSelectorOutlineWidth, colors.period_selector_border_color);
        let shape: Arc<dyn Shape> = Arc::new(period_selector_container_shape());
        toggle_modifier = toggle_modifier.border_stroke(border_stroke, shape);
    }
    if let Some(analog) = &analog {
        toggle_modifier = toggle_modifier.focus_requester(&analog.am_pm_node_focus_requester);
    }

    let style_for = move |checked: bool| {
        if use_updated_toggle && checked {
            named_args!(style.copy(font_weight = Some(FontWeight::Bold)))
        } else {
            style.clone()
        }
    };
    let to_am = {
        let state = state.clone();
        Rc::new(move || {
            if state.is_pm() && state.is_hour_input_valid() {
                state.set_hour(state.hour() - 12);
            }
        }) as Rc<dyn Fn()>
    };
    let to_pm = {
        let state = state.clone();
        Rc::new(move || {
            if !state.is_pm() && state.is_hour_input_valid() {
                state.set_hour(state.hour() + 12);
            }
        }) as Rc<dyn Fn()>
    };

    Layout(
        modifier = toggle_modifier,
        measure_policy = move |scope: &MeasureScope, measurables: &[&dyn Measurable], constraints: Constraints| {
            measure_policy(scope, measurables, constraints)
        },
        content = move || {
            let am_text = get_string(Strings::TimePickerAM);
            let pm_text = get_string(Strings::TimePickerPM);
            let (am_style, pm_style) = (style_for(!state.is_pm()), style_for(state.is_pm()));
            if use_updated_toggle {
                if !state.is24hour() {
                    if has_side_control_column {
                        SideControlItem(!state.is_pm(), to_am.clone(), colors, move || {
                            Text(am_text.clone(), style = am_style.clone(), max_lines = 1);
                        });
                        SideControlItem(state.is_pm(), to_pm.clone(), colors, move || {
                            Text(pm_text.clone(), style = pm_style.clone(), max_lines = 1);
                        });
                    } else {
                        let auto_size_am = auto_size.clone();
                        ToggleItem(
                            !state.is_pm(),
                            to_am.clone(),
                            colors,
                            Arc::new(CircleShape),
                            shapes.clone(),
                            move || {
                                Text(
                                    am_text.clone(),
                                    style = am_style.clone(),
                                    line_height = line_height,
                                    max_lines = 1,
                                    auto_size = Some(auto_size_am.clone()),
                                );
                            },
                        );
                        let auto_size_pm = auto_size.clone();
                        ToggleItem(
                            state.is_pm(),
                            to_pm.clone(),
                            colors,
                            Arc::new(CircleShape),
                            shapes.clone(),
                            move || {
                                Text(
                                    pm_text.clone(),
                                    style = pm_style.clone(),
                                    line_height = line_height,
                                    max_lines = 1,
                                    auto_size = Some(auto_size_pm.clone()),
                                );
                            },
                        );
                    }
                }
                if let Some(toggle) = &toggle {
                    toggle();
                }
            } else {
                let auto_size_am = auto_size.clone();
                ToggleItem(!state.is_pm(), to_am.clone(), colors, start_shape.clone(), shapes.clone(), move || {
                    Text(
                        am_text.clone(),
                        style = am_style.clone(),
                        line_height = line_height,
                        max_lines = 1,
                        auto_size = Some(auto_size_am.clone()),
                    );
                });
                Spacer(
                    Modifier
                        .layout_id("Spacer")
                        .z_index(SeparatorZIndex)
                        .fill_max_size()
                        .background(colors.period_selector_border_color),
                );
                let auto_size_pm = auto_size.clone();
                ToggleItem(state.is_pm(), to_pm.clone(), colors, end_shape.clone(), shapes.clone(), move || {
                    Text(
                        pm_text.clone(),
                        style = pm_style.clone(),
                        line_height = line_height,
                        max_lines = 1,
                        auto_size = Some(auto_size_pm.clone()),
                    );
                });
            }
        },
    );
}

/// The old toggle's shape (Compose's `PeriodSelectorContainerShape.value as CornerBasedShape`): the theme's small
/// corners.
#[track_caller]
fn period_selector_container_shape() -> CornerBasedShape {
    corner_based_shape_of(&*TimePickerTokens::PeriodSelectorContainerShape.value())
        .expect("the period selector's shape is a CornerBasedShape")
}

/// The toggle buttons' shapes (the updated toggle's): round at rest, 12 dp corners pressed and checked.
fn period_toggle_button_shapes() -> ToggleButtonShapes {
    ToggleButtonShapes::new(
        Arc::new(CircleShape),
        Arc::new(RoundedCornerShape(Dp(12.0))),
        Arc::new(RoundedCornerShape(Dp(12.0))),
    )
}

/// A period of the side column (Compose's private `SideControlItem`): a 40 dp tall toggle button (at least 40 dp
/// wide, 4 dp in at its sides) in the period's colors, the unchecked one drawn over the checked one, selected to
/// accessibility as `checked`, in the middle of a 48 dp box (the minimum interactive size 48 dp inside).
#[kompozable]
fn SideControlItem(checked: bool, on_click: Rc<dyn Fn()>, colors: TimeInputColors, content: impl Fn() + 'static) {
    let toggle_button_colors = named_args!(ToggleButtonDefaults.colors(
        container_color = colors.period_selector_container_color,
        content_color = colors.period_selector_content_color,
        checked_container_color = colors.period_selector_selected_container_color,
        checked_content_color = colors.period_selector_selected_content_color,
    ));
    let content: Rc<dyn Fn()> = Rc::new(content);
    KompozitionLocalProvider(&[LocalMinimumInteractiveComponentSize.provides(MinimumInteractiveSize)], move || {
        let (on_click, content) = (on_click.clone(), content.clone());
        Box(
            modifier = Modifier.default_min_size(MinimumInteractiveSize, MinimumInteractiveSize),
            content_alignment = Alignment::Center,
            content = move || {
                let (on_click, content) = (on_click.clone(), content.clone());
                ToggleButton(
                    checked,
                    move |_| on_click(),
                    modifier = Modifier
                        .z_index(if checked { 0.0 } else { 1.0 })
                        .height(Dp(40.0))
                        .default_min_size(Dp(40.0), Dp::Unspecified)
                        .semantics(move |s| s.set_selected(checked)),
                    shapes = period_toggle_button_shapes(),
                    colors = toggle_button_colors,
                    content_padding = PaddingValues::hv(Dp(4.0), Dp(0.0)),
                    content = move || content(),
                );
            },
        );
    });
}

/// A half of the period toggle (Compose's private `ToggleItem`), filling it, the unchecked one drawn over the checked
/// one, selected to accessibility as `checked`: the updated toggle's a toggle button in the period's colors, the old
/// one's a text button in `shape` in the period's colors as `checked` or not; 4 dp in at its sides.
#[kompozable]
fn ToggleItem(
    checked: bool,
    on_click: Rc<dyn Fn()>,
    colors: TimeInputColors,
    shape: Arc<dyn Shape>,
    shapes: Option<TimePickerShapes>,
    content: impl Fn() + 'static,
) {
    if use_updated_toggle(&shapes) {
        let toggle_button_colors = named_args!(ToggleButtonDefaults.colors(
            container_color = colors.period_selector_container_color,
            content_color = colors.period_selector_content_color,
            checked_container_color = colors.period_selector_selected_container_color,
            checked_content_color = colors.period_selector_selected_content_color,
        ));
        ToggleButton(
            checked,
            move |_| on_click(),
            modifier = Modifier
                .z_index(if checked { 0.0 } else { 1.0 })
                .fill_max_size()
                .semantics(move |s| s.set_selected(checked)),
            shapes = period_toggle_button_shapes(),
            colors = toggle_button_colors,
            content_padding = PaddingValues::hv(PeriodTogglePaddingSmall, Dp(0.0)),
            content = content,
        );
    } else {
        let content_color = colors.period_selector_content_color_for(checked);
        let container_color = colors.period_selector_container_color_for(checked);

        TextButton(
            modifier = Modifier
                .z_index(if checked { 0.0 } else { 1.0 })
                .fill_max_size()
                .semantics(move |s| s.set_selected(checked)),
            content_padding = PaddingValues::hv(PeriodTogglePaddingSmall, Dp(0.0)),
            shape = shape,
            on_click = move || on_click(),
            content = content,
            colors =
                ButtonDefaults.text_button_colors(content_color = content_color, container_color = container_color),
        );
    }
}

/// The colon between the hour and the minute (Compose's private `DisplaySeparator`): centered in its box, 4 dp up,
/// no semantics.
#[kompozable]
pub(super) fn DisplaySeparator(modifier: Modifier) {
    let style = named_args!(LocalTextStyle.current().copy(
        text_align = TextAlign::Center,
        line_height_style = Some(named_args!(LineHeightStyle(LineHeightAlignment::Center, Trim::Both))),
    ));

    Box(
        modifier = modifier.clear_and_set_semantics(|_| {}),
        content_alignment = Alignment::Center,
        content = move || {
            Text(
                ":",
                color = TimeInputTokens::TimeFieldSeparatorColor.value(),
                style = style.clone(),
                modifier = Modifier.offset(Dp(0.0), Dp(-4.0)),
            );
        },
    );
}

/// The hour's or the minute's box (Compose's private `TimeSelector`): a selectable surface, a radio button to
/// accessibility described "Select hour" or "Select minutes", showing `value` in two digits (described as a time:
/// "9 o'clock", "30 minutes"); selected while `selection` is being picked, a click picks it and calls
/// `on_selector_activated`. Not `is_valid`: in the error colors. In `shapes`' time field shape (else the tokens'),
/// a vibrant one outlined 2 dp in the primary (error) color while selected.
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub(super) fn TimeSelector(
    modifier: Modifier,
    value: i32,
    time_picker_state: Rc<dyn TimePickerState>,
    selection: TimePickerSelectionMode,
    colors: TimeInputColors,
    is_valid: bool,
    shapes: Option<TimePickerShapes>,
    on_selector_activated: Rc<dyn Fn()>,
) {
    // (Compose's `LaunchedEffect(isValid) { if (!isValid) {} }`, which does nothing)
    LaunchedEffect(is_valid, async move {});

    let selected = time_picker_state.selection() == selection;
    let selector_content_description = get_string(if selection == TimePickerSelectionMode::Hour {
        Strings::TimePickerHourSelection
    } else {
        Strings::TimePickerMinuteSelection
    });

    let container_color = if is_valid {
        colors.time_selector_container_color_for(selected)
    } else {
        MaterialTheme::color_scheme().error_container
    };
    let content_color = if is_valid {
        colors.time_selector_content_color_for(selected)
    } else {
        MaterialTheme::color_scheme().on_error_container
    };
    let border = if or_vibrant(&shapes, false, true) && selected {
        Some(BorderStroke(
            Dp(2.0),
            if is_valid { MaterialTheme::color_scheme().primary } else { MaterialTheme::color_scheme().error },
        ))
    } else {
        None
    };
    let shape = match &shapes {
        Some(shapes) => shapes.time_field_shape.clone(),
        None => TimePickerTokens::TimeSelectorContainerShape.value(),
    };

    let click_state = time_picker_state.clone();
    SelectableSurface(
        selected,
        move || {
            if selection != click_state.selection() {
                click_state.set_selection(selection);
            }
            on_selector_activated();
        },
        modifier = modifier.semantics(
            merge_descendants = true,
            properties = move |s| {
                s.set_role(Role::RadioButton);
                s.set_content_description(selector_content_description.clone());
            },
        ),
        shape = shape,
        color = container_color,
        border = border,
        content = move || {
            let value_content_description = number_content_description(selection, time_picker_state.is24hour(), value);
            let text = to_local_string_min(value, 2, &default_locale());

            Box(
                content_alignment = Alignment::Center,
                content = move || {
                    Text(
                        text.clone(),
                        modifier =
                            Modifier.semantics(move |s| s.set_content_description(value_content_description.clone())),
                        color = content_color,
                    );
                },
            );
        },
    );
}
