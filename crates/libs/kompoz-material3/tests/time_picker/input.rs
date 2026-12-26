//! The time input and the scroll input: what is typed (24- and 12-hour clocks, moving on, errors), the scroll
//! input's wheels and its ScrollField.

use super::*;

/// The time input in Compose 1.6's ways (its input transformation): what is typed is what the state holds
/// as typed (`hourInput`, `minuteInput`): a number up to 99 is taken, an hour over 23 flagged an error, a digit
/// typed into a full field starts it over with that digit, more than two digits at once are an error (a reject
/// haptic), an emptied field sets 0, what isn't a
/// number is refused; two digits of an hour move on to the minute. The fields' "Saat"/"Dakika" are their supporting
/// texts (no semantics, as Compose's: found among the drawn texts).
pub(crate) fn time_input_types_hours_and_minutes() {
    let cell = state_cell();
    let c = cell.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let c = c.clone();
            Turkish(move || {
                let s = remember_time_picker_state(initial_hour = 9, initial_minute = 30);
                *c.borrow_mut() = Some(s.clone());
                TimeInput(s);
            });
        }),
        IntSize::new(400, 800),
    );
    let haptics = Rc::new(HapticPlatform::default());
    rule.host().set_callbacks(haptics.clone());
    rule.wait_for_idle();
    let state = state_of(&cell);
    let texts = rule.drawn_texts();
    assert!(texts.contains(&"Saat".to_string()) && texts.contains(&"Dakika".to_string()), "{texts:?}");
    let hour_field = || rule.on_node_with_content_description("saat");
    let minute_field = || rule.on_node_with_content_description("dakika");
    // The hour field has the focus, its caret at its start (1.6's text field state): a digit typed into its two
    // starts it over; two digits are a whole hour, on to the minute.
    hour_field().assert_text_equals(&["09"]);
    type_text(&rule, "1");
    assert_eq!((state.hour(), state.selection()), (1, TimePickerSelectionMode::Hour));
    hour_field().assert_text_equals(&["1"]);
    type_text(&rule, "4");
    settle(&rule);
    assert_eq!((state.hour(), state.selection()), (14, TimePickerSelectionMode::Minute));
    // Back to the hour by its box: a digit typed at the end of the two starts it over with that digit.
    rule.on_node_with_content_description("Saat seçin").perform_click();
    settle(&rule);
    assert_eq!(state.selection(), TimePickerSelectionMode::Hour);
    type_text(&rule, "7");
    assert_eq!(state.hour(), 7);
    hour_field().assert_text_equals(&["7"]);
    type_text(&rule, "5"); // 75 isn't an hour: taken as typed, flagged, staying on the hour
    assert_eq!((state.hour(), state.hour_input(), state.selection()), (7, 75, TimePickerSelectionMode::Hour));
    assert!(!state.is_hour_input_valid());
    assert!(drawn(&rule).contains("Saat 0-23 arasında olmalıdır"), "{}", drawn(&rule));
    key(&rule, Key::Backspace);
    assert_eq!((state.hour(), state.hour_input()), (7, 7));
    // More than two digits at once: refused as an error.
    type_text(&rule, "123");
    assert_eq!(state.hour(), 7);
    hour_field().assert_text_equals(&["7"]);
    assert_eq!(haptics.feedbacks.borrow().as_slice(), &[HapticFeedbackType::Reject]);
    // On to the minutes by their box: the hour's box shows it in full.
    rule.on_node_with_content_description("Dakikayı seçin").perform_click();
    settle(&rule);
    assert_eq!(state.selection(), TimePickerSelectionMode::Minute);
    assert!(exists_text(&rule, "07"));
    minute_field().assert_text_equals(&["30"]);
    key(&rule, Key::MoveEnd);
    key(&rule, Key::Backspace);
    key(&rule, Key::Backspace); // emptied: the minute is 0
    assert_eq!(state.minute(), 0);
    minute_field().assert_text_equals(&[""]);
    type_text(&rule, "x"); // not a number: refused
    assert_eq!(state.minute(), 0);
    minute_field().assert_text_equals(&[""]);
    type_text(&rule, "45");
    assert_eq!(state.minute(), 45);
    minute_field().assert_text_equals(&["45"]);
}

/// A 12-hour clock's input: an hour over 1 moves on to the minute; the hour typed is in the half of the day the
/// period toggle says (an emptied field in the afternoon is 12; "13" in it is 25, an error: "Hour must be 1–12").
pub(crate) fn time_input_on_a_twelve_hour_clock_moves_on_and_flags_errors() {
    let cell = state_cell();
    let c = cell.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let s = remember_time_picker_state(initial_hour = 9, initial_minute = 30, is_24_hour = false);
        *c.borrow_mut() = Some(s.clone());
        TimeInput(s);
    }));
    let state = state_of(&cell);
    // The hour field has the focus, its caret at its start: a digit from 2 is a whole hour of a 12-hour clock.
    type_text(&rule, "3");
    settle(&rule);
    assert_eq!((state.hour(), state.selection()), (3, TimePickerSelectionMode::Minute));
    rule.on_node_with_text("PM").perform_click();
    rule.wait_for_idle();
    assert_eq!(state.hour(), 15);
    assert!(exists_text(&rule, "03"));
    rule.on_node_with_content_description("Select hour").perform_click();
    settle(&rule);
    // (the field set again from the state, its caret at its start)
    rule.on_node_with_content_description("for hour").assert_text_equals(&["03"]);
    key(&rule, Key::Delete);
    key(&rule, Key::Delete);
    assert_eq!(state.hour(), 12); // emptied, in the afternoon
    type_text(&rule, "1");
    assert_eq!((state.hour(), state.selection()), (13, TimePickerSelectionMode::Hour));
    type_text(&rule, "3"); // "13" in the afternoon is 25: an error
    assert_eq!((state.hour(), state.hour_input()), (13, 25));
    assert!(!state.is_input_valid());
    assert!(drawn_has(&rule, "Hour must be 1–12"), "{}", drawn(&rule));
}

/// The scroll input: its wheels say the time; scrolled with the keys they set the state's time, and the time set
/// elsewhere scrolls them; with a toggle, the side column holds AM, PM and it, the wheels 136 dp tall.
pub(crate) fn time_scroll_follows_and_sets_the_time() {
    let cell = state_cell();
    let c = cell.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let s = remember_time_picker_state(initial_hour = 9, initial_minute = 30, is_24_hour = false);
            *c.borrow_mut() = Some(s.clone());
            Column(
                content = move || {
                    TimeScroll(s.clone(), TimePickerDefaults.shapes());
                    ToggleTimeScroll(
                        s.clone(),
                        TimePickerDefaults.shapes(),
                        toggle = || Text("toggle", modifier = Modifier.test_tag("toggle")),
                    );
                },
            );
        }),
        IntSize::new(500, 900),
    );
    let state = state_of(&cell);
    let wheel = |index: usize, of: &str| rule.on_all_nodes_with_content_description(of).get(index);
    let description = |index: usize, of: &str| {
        wheel(index, of).fetch_semantics_node().config().get(SemanticsProperties::StateDescription)
    };
    assert_eq!(description(0, "Select hour").as_deref(), Some("9 o'clock"));
    assert_eq!(description(0, "Select minutes").as_deref(), Some("30 minutes"));
    wheel(0, "Select minutes").request_focus();
    rule.wait_for_idle();
    key(&rule, Key::DirectionDown);
    settle(&rule);
    assert_eq!(state.minute(), 31);
    assert_eq!(description(1, "Select minutes").as_deref(), Some("31 minutes"));
    state.set_hour(16);
    settle(&rule);
    assert_eq!(description(0, "Select hour").as_deref(), Some("4 o'clock"));
    // The side column: AM and PM over the toggle; a wheel 136 dp tall beside it.
    let pm = rule.on_all_nodes_with_text("PM").get(1).get_unclipped_bounds_in_root();
    let toggle = rule.on_node_with_tag("toggle").get_unclipped_bounds_in_root();
    assert!(toggle.top > pm.bottom, "{pm:?} {toggle:?}");
    let side = wheel(1, "Select hour").get_unclipped_bounds_in_root();
    assert!(near(side.height(), 136.0, 0.5) && near(side.width(), 100.0, 0.5), "{side:?}");
}

/// ScrollField itself: its state goes round its options from the index given; `selected_option =` and the target
/// follow; its colors' defaults and copy.
pub(crate) fn scroll_field_goes_round_its_options() {
    let cs = light_color_scheme();
    type FieldCell = Rc<RefCell<Option<(ScrollFieldState, ScrollFieldColors)>>>;
    let cell: FieldCell = Rc::new(RefCell::new(None));
    let c = cell.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let state = remember_scroll_field_state(5, index = 3);
        *c.borrow_mut() = Some((state.clone(), ScrollFieldDefaults.colors()));
        ScrollField(
            state,
            Some("Five".to_string()),
            modifier = Modifier.size_wh(Dp(100.0), ScrollFieldDefaults::ScrollFieldHeight),
        );
    }));
    let (state, colors) = cell.borrow().clone().unwrap();
    assert_eq!((state.item_count(), state.selected_option(), state.target_option()), (5, 3, 3));
    let wheel = || rule.on_node_with_content_description("Five");
    assert_eq!(
        wheel().fetch_semantics_node().config().get(SemanticsProperties::StateDescription).as_deref(),
        Some("3")
    );
    wheel().request_focus();
    rule.wait_for_idle();
    key(&rule, Key::DirectionDown);
    settle(&rule);
    key(&rule, Key::DirectionDown);
    settle(&rule);
    assert_eq!(state.selected_option(), 0); // round past the last
    state.set_selected_option(4);
    rule.wait_for_idle();
    assert_eq!(state.selected_option(), 4);
    assert_eq!(
        (colors.container_color, colors.content_color, colors.selected_content_color),
        (cs.surface_container_lowest, cs.outline, cs.on_surface)
    );
    assert_eq!(named_args!(colors.copy(content_color = Color::Unspecified)), colors);
}
