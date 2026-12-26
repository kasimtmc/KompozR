//! The clock dial: picking hours then minutes, 12- and 24-hour dials, the layouts for the window and the dial's
//! size, what the parts tell accessibility, the dial's keys out of touch mode.

use super::*;

/// A 24-hour dial (`rememberTimePickerState(9, 30)`: Compose's default is the locale's, Turkish's is 24 hours).
/// M15's 24-hour dial: 0..11 outside (`Hours[i] % 12`, one digit as `toLocalString()` writes it), 12..23 inside.
/// The dial's numbers are found by their descriptions (Compose's numbers clear their text's semantics: "15 saat",
/// "40 dakika"); the hour box is described "Saat seçin" (Compose's `TimePickerHourSelection`).
pub(crate) fn time_picker_dial_picks_hours_then_minutes() {
    let cell = state_cell();
    let c = cell.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let c = c.clone();
            Turkish(move || {
                let s = remember_time_picker_state(initial_hour = 9, initial_minute = 30);
                *c.borrow_mut() = Some(s.clone());
                TimePicker(s, layout_type = TimePickerLayoutType::Vertical);
            });
        }),
        IntSize::new(400, 800),
    );
    let state = state_of(&cell);
    assert!(state.is24hour(), "Turkish writes times on a 24-hour clock");
    // 24-hour dial: 0..11 outside, 12..23 inside, 32 dp in.
    let outer_top = described(&rule, "0 saat");
    let inner_top = described(&rule, "12 saat");
    assert!(exists_text(&rule, "09"));
    assert!(near(outer_top.center().x, inner_top.center().x, 0.5), "{outer_top:?} {inner_top:?}");
    assert!(near(inner_top.top - outer_top.top, 32.0, 0.5), "{outer_top:?} {inner_top:?}");
    rule.on_node_with_content_description("15 saat").perform_click(); // the inner ring
    settle(&rule);
    assert_eq!(state.hour(), 15);
    assert_eq!(state.selection(), TimePickerSelectionMode::Minute);
    assert!(exists_described(&rule, "55 dakika") && !exists_described(&rule, "23 saat")); // the minutes now
    // Drag round to 22 past: the minute follows the finger, less the touch slop (Compose's detectDragGestures gives
    // its first move less the slop: a drag to 22.2 picks 21, one to 23.2 picks 22); letting go keeps to
    // the minutes.
    let top = described(&rule, "0 dakika").center();
    let left = described(&rule, "45 dakika").center();
    let center = Offset::new(top.x, left.y);
    let on_dial = |minute: f32, r: f32| {
        let a = minute * std::f32::consts::PI / 30.0;
        Offset::new(center.x + r * a.sin(), center.y - r * a.cos())
    };
    swipe(&rule, on_dial(15.0, 90.0), on_dial(23.2, 90.0), 10);
    settle(&rule);
    assert_eq!(state.minute(), 22);
    assert_eq!(state.selection(), TimePickerSelectionMode::Minute);
    tap(&rule, on_dial(41.4, 101.0)); // a tap beside 40 picks 40
    settle(&rule);
    assert_eq!(state.minute(), 40);
    // Back to the hours with the hour box; a drag that ends on the outer 3 picks 3 and moves on.
    rule.on_node_with_content_description("Saat seçin").perform_click();
    settle(&rule);
    assert_eq!(state.selection(), TimePickerSelectionMode::Hour);
    assert!(exists_described(&rule, "23 saat"));
    swipe(&rule, on_dial(30.0, 70.0), on_dial(15.0, 100.0), 10);
    settle(&rule);
    assert_eq!((state.hour(), state.minute()), (3, 40));
    assert_eq!(state.selection(), TimePickerSelectionMode::Minute);
    assert!(exists_text(&rule, "03") && exists_text(&rule, "40"));
}

/// A window wider than tall lays the picker out side by side (Compose's `TimePickerDefaults.layoutType()`, Compose
/// for desktop's actual: the window's container size).
pub(crate) fn time_picker_lays_out_side_by_side_in_landscape() {
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(|| {
            TimePicker(remember_time_picker_state(initial_hour = 9, initial_minute = 30, is_24_hour = false));
        }),
        IntSize::new(800, 400),
    );
    let hour = text_bounds(&rule, "09");
    let minute = text_bounds(&rule, "30");
    let am = text_bounds(&rule, "AM");
    let twelve = described(&rule, "12 o'clock");
    assert!(near(hour.top, minute.top, 0.5) && minute.left > hour.right, "{hour:?} {minute:?}"); // the time in a row...
    assert!(am.top > hour.bottom && twelve.left > minute.right + 52.0, "{am:?} {twelve:?}"); // ...over the period, the dial beside
}

/// A 12-hour clock: AM and PM beside the time, the hours 12, 1..11 (Compose's texts by language: Turkish's "ÖÖ" and
/// "ÖS").
pub(crate) fn time_picker_twelve_hour_clock() {
    let cell = state_cell();
    let c = cell.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let c = c.clone();
            Turkish(move || {
                let s = remember_time_picker_state(initial_hour = 21, initial_minute = 5, is_24_hour = false);
                *c.borrow_mut() = Some(s.clone());
                TimePicker(s, layout_type = TimePickerLayoutType::Vertical);
            });
        }),
        IntSize::new(400, 800),
    );
    let state = state_of(&cell);
    assert!(exists_text(&rule, "09") && exists_text(&rule, "05") && !exists_described(&rule, "Saat 0"));
    rule.on_node_with_text("ÖÖ").perform_click();
    rule.wait_for_idle();
    assert_eq!(state.hour(), 9);
    rule.on_node_with_content_description("Saat 12").perform_click(); // 12 in the morning
    settle(&rule);
    assert_eq!(state.hour(), 0);
    assert!(exists_text(&rule, "12"));
    assert_eq!(state.selection(), TimePickerSelectionMode::Minute);
    rule.on_node_with_text("ÖS").perform_click();
    rule.wait_for_idle();
    assert_eq!(state.hour(), 12);
}

/// Compose for desktop's `TimePickerDefaults.layoutType()`: side by side when the window is wider than tall; the
/// side-by-side dial is 256 dp from a height of 384 dp, 238 from 330, else 200 (its numbers' ring the dial's 101/256).
pub(crate) fn time_picker_layout_and_dial_size_follow_the_window() {
    let layout: Rc<RefCell<Option<TimePickerLayoutType>>> = Rc::new(RefCell::new(None));
    let height = mutable_state_of(400.0_f32);
    let (l, h) = (layout.clone(), height.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            *l.borrow_mut() = Some(TimePickerDefaults.layout_type());
            Box(
                modifier = Modifier.height(Dp(h.get())),
                content = || {
                    TimePicker(
                        remember_time_picker_state(initial_hour = 9, initial_minute = 30, is_24_hour = false),
                        layout_type = TimePickerLayoutType::Horizontal,
                    );
                },
            );
        }),
        IntSize::new(800, 600),
    );
    assert_eq!(*layout.borrow(), Some(TimePickerLayoutType::Horizontal));
    let ring =
        |rule: &KompozTestRule| described(rule, "6 o'clock").center().y - described(rule, "12 o'clock").center().y;
    assert!(near(ring(&rule), 2.0 * 101.0, 0.6), "{}", ring(&rule));
    height.set(340.0);
    rule.wait_for_idle();
    assert!(near(ring(&rule), 2.0 * 238.0 * 101.0 / 256.0, 0.6), "{}", ring(&rule));
    height.set(300.0);
    rule.wait_for_idle();
    assert!(near(ring(&rule), 2.0 * 200.0 * 101.0 / 256.0, 0.6), "{}", ring(&rule));
    rule.host().set_viewport_size(IntSize::new(600, 800));
    rule.wait_for_idle();
    assert_eq!(*layout.borrow(), Some(TimePickerLayoutType::Vertical));
}

pub(crate) fn selected(rule: &KompozTestRule, description: &str) -> Option<bool> {
    let node = if description.starts_with("Select") {
        rule.on_node_with_content_description(description)
    } else {
        dial(rule, description)
    };
    node.fetch_semantics_node().config().get(SemanticsProperties::Selected)
}

/// The boxes are radio buttons described by what they pick and their value ("Select hour", "9 o'clock"), selected
/// while picked; the dial's numbers are described as times, the one under the selector selected, ordered for
/// traversal; the period toggle is a traversal group described "Select AM or PM", its halves selected as the time
/// is; the picker is a traversal group.
pub(crate) fn time_picker_parts_tell_accessibility_what_they_are() {
    let cell = state_cell();
    let c = cell.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let s = remember_time_picker_state(initial_hour = 9, initial_minute = 30, is_24_hour = false);
        *c.borrow_mut() = Some(s.clone());
        TimePicker(s, modifier = Modifier.test_tag("picker"), layout_type = TimePickerLayoutType::Vertical);
    }));
    let state = state_of(&cell);
    let hour_box = rule.on_node_with_content_description("Select hour").fetch_semantics_node();
    assert_eq!(hour_box.config().get(SemanticsProperties::Role), Some(Role::RadioButton));
    assert_eq!(
        hour_box.config().get(SemanticsProperties::ContentDescription),
        Some(vec!["Select hour".to_string(), "9 o'clock".to_string()])
    );
    assert_eq!(selected(&rule, "Select hour"), Some(true));
    assert_eq!(selected(&rule, "Select minutes"), Some(false));
    assert_eq!(selected(&rule, "9 o'clock"), Some(true)); // under the selector
    assert_eq!(selected(&rule, "10 o'clock"), Some(false));
    let toggle = rule.on_node_with_content_description("Select AM or PM").fetch_semantics_node();
    assert_eq!(toggle.config().get(SemanticsProperties::IsTraversalGroup), Some(true));
    let selected_text =
        |text: &str| rule.on_node_with_text(text).fetch_semantics_node().config().get(SemanticsProperties::Selected);
    assert_eq!((selected_text("AM"), selected_text("PM")), (Some(true), Some(false)));
    let picker = rule.on_node_with_tag("picker").fetch_semantics_node();
    assert_eq!(picker.config().get(SemanticsProperties::IsTraversalGroup), Some(true));
    let index = |d: &str| dial(&rule, d).fetch_semantics_node().config().get(SemanticsProperties::TraversalIndex);
    assert_eq!((index("12 o'clock"), index("3 o'clock")), (Some(1.0), Some(4.0)));
    // The minutes; a 24-hour clock's hours.
    rule.on_node_with_content_description("Select minutes").perform_click();
    settle(&rule);
    assert!(exists_dial(&rule, "30 minutes") && exists_dial(&rule, "55 minutes"));
    assert_eq!(selected(&rule, "30 minutes"), Some(true));
    assert_eq!(selected(&rule, "Select minutes"), Some(true));
    state.set_is24hour(true);
    state.set_selection(TimePickerSelectionMode::Hour);
    settle(&rule);
    assert!(exists_dial(&rule, "13 hours") && exists_dial(&rule, "0 hours"));
    // (1.6: the inner ring's after the outer ring's twelve, from 13)
    assert_eq!(index("13 hours"), Some(14.0));
    assert!(exists_dial(&rule, "9 hours"));
}

/// Out of touch mode the dial's numbers take the focus once a box was activated (1.6): the selected number takes
/// it, the arrows move it on (down, right) and back (up, left), Enter picks the number (at once: a snap; from the
/// keyboard it stays on the hours), Tab leaves the dial for the minute box.
pub(crate) fn dial_numbers_take_keys_out_of_touch_mode() {
    let cell = state_cell();
    let c = cell.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let s = remember_time_picker_state(initial_hour = 9, initial_minute = 30, is_24_hour = false);
        *c.borrow_mut() = Some(s.clone());
        TimePicker(s, layout_type = TimePickerLayoutType::Vertical);
    }));
    let state = state_of(&cell);
    key(&rule, Key::Tab); // keyboard mode
    // Not focusable until a box is activated.
    dial(&rule, "3 o'clock").request_focus();
    rule.wait_for_idle();
    dial(&rule, "3 o'clock").assert_is_not_focused();
    rule.on_node_with_content_description("Select hour").request_focus();
    rule.wait_for_idle();
    key(&rule, Key::Enter);
    settle(&rule);
    dial(&rule, "9 o'clock").assert_is_focused();
    key(&rule, Key::DirectionDown);
    dial(&rule, "10 o'clock").assert_is_focused();
    key(&rule, Key::DirectionDown);
    dial(&rule, "11 o'clock").assert_is_focused();
    key(&rule, Key::DirectionLeft);
    dial(&rule, "10 o'clock").assert_is_focused();
    key(&rule, Key::Enter);
    settle(&rule);
    assert_eq!((state.hour(), state.selection()), (10, TimePickerSelectionMode::Hour));
    key(&rule, Key::Tab);
    rule.on_node_with_content_description("Select minutes").assert_is_focused();
}
