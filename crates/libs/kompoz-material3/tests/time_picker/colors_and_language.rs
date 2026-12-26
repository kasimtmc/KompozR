//! The colors (from the scheme, copied, the vibrant defaults and shapes) and the texts of the platform's
//! language as it changes.

use super::*;

pub(crate) type ColorsCell = Rc<RefCell<Option<TimePickerColors>>>;

pub(crate) fn time_picker_colors_come_from_the_scheme_and_copy_what_is_given() {
    let cs = light_color_scheme();
    let (colors, given): (ColorsCell, ColorsCell) = (Rc::new(RefCell::new(None)), Rc::new(RefCell::new(None)));
    let (c, g) = (colors.clone(), given.clone());
    let red = Color::hex(0xFF0000);
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        *c.borrow_mut() = Some(TimePickerDefaults.colors());
        let mine = TimePickerDefaults.colors(
            time_selector_selected_content_color = Color::hex(0x123456),
            time_selector_content_color = Color::hex(0x654321),
            period_selector_selected_content_color = Color::hex(0x00AA00),
            clock_dial_color = red,
        );
        *g.borrow_mut() = Some(mine);
        TimePicker(
            remember_time_picker_state(initial_hour = 9, initial_minute = 30, is_24_hour = false),
            colors = mine,
            layout_type = TimePickerLayoutType::Vertical,
        );
    }));
    let colors = colors.borrow().unwrap();
    let expected = TimePickerColors::new(
        cs.surface_container_highest,
        cs.primary,
        cs.surface_container_high,
        cs.outline,
        cs.on_primary,
        cs.on_surface,
        // (1.6's updated AM/PM toggle, on by default: the primary container, the lowest surface container)
        cs.primary_container,
        cs.surface_container_lowest,
        cs.on_primary_container,
        cs.on_surface_variant,
        cs.primary_container,
        cs.surface_container_highest,
        cs.on_primary_container,
        cs.on_surface,
    );
    assert_eq!(colors, expected);
    assert_eq!(colors.clock_dial_selected_content_color, cs.on_primary);
    // Compose's copy: the dial's color is by default the container's.
    let copied = colors.copy();
    assert_eq!(copied.clock_dial_color, colors.container_color);
    assert_eq!(
        named_args!(colors.copy(clock_dial_color = Color::Unspecified)).clock_dial_color,
        colors.clock_dial_color
    );
    // Compose's equals leaves the dial's content colors out.
    assert_eq!(
        named_args!(colors.copy(clock_dial_color = colors.clock_dial_color, clock_dial_selected_content_color = red)),
        colors
    );
    assert_ne!(named_args!(colors.copy(clock_dial_color = colors.clock_dial_color, selector_color = red)), colors);
    // The colors given, drawn: the selected hour box's text, the minute's, AM's, the dial.
    let given = given.borrow().unwrap();
    assert_eq!(given.clock_dial_color, red);
    assert_eq!(given.selector_color, cs.primary);
    let canvas = rule.draw();
    let color_of = |text: &str| canvas.texts.iter().position(|t| t == text).map(|i| canvas.colors[i]);
    assert_eq!(color_of("09"), Some(Color::hex(0x123456)));
    assert_eq!(color_of("30"), Some(Color::hex(0x654321)));
    assert_eq!(color_of("AM"), Some(Color::hex(0x00AA00)));
    assert_eq!(color_of("PM"), Some(cs.on_surface_variant));
    assert_eq!(color_of("10"), Some(cs.on_surface)); // a dial number: the unselected content color
    assert!(canvas.rect_colors.contains(&red) && canvas.rect_colors.contains(&cs.primary));
}

/// The pickers' texts follow `LocalStrings`' language as it changes (Compose's `getString` reads it): AM/PM, the
/// boxes' and fields' descriptions, the fields' supporting texts, the dial's descriptions.
pub(crate) fn time_pickers_follow_the_platforms_language_live() {
    let turkish = mutable_state_of(false);
    let t = turkish.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let strings = if t.get() { Strings::turkish() } else { Strings::english() };
            KompozitionLocalProvider(&[LocalStrings.provides(strings)], || {
                Column(
                    content = || {
                        TimePicker(
                            remember_time_picker_state(initial_hour = 21, initial_minute = 5, is_24_hour = false),
                            layout_type = TimePickerLayoutType::Vertical,
                        );
                        TimeInput(remember_time_picker_state(
                            initial_hour = 10,
                            initial_minute = 30,
                            is_24_hour = false,
                        ));
                    },
                );
            });
        }),
        IntSize::new(400, 1200),
    );
    assert!(rule.on_all_nodes_with_text("AM").len() == 2 && exists_dial(&rule, "9 o'clock"));
    assert!(exists_described(&rule, "Select hour") && exists_described(&rule, "for minutes"));
    assert!(drawn(&rule).contains("Hour") && !drawn(&rule).contains("Saat"));
    turkish.set(true);
    rule.wait_for_idle();
    assert!(rule.on_all_nodes_with_text("ÖÖ").len() == 2 && !exists_text(&rule, "AM"));
    assert!(exists_dial(&rule, "Saat 9") && !exists_dial(&rule, "9 o'clock"));
    assert!(exists_described(&rule, "Saat seçin") && exists_described(&rule, "dakika"));
    assert!(drawn(&rule).contains("Saat") && !drawn(&rule).contains("Hour"));
}

pub(crate) type VibrantCell =
    Rc<RefCell<Option<(TimePickerColors, TimeInputColors, TimeInputColors, TimePickerShapes)>>>;

/// The vibrant defaults (Compose's `vibrantColors()`, `TimeInputDefaults`, `shapes()`), the input's text field colors,
/// the flag's old toggle, and a vibrant picker's look: larger fields, the selected one outlined in the primary color.
pub(crate) fn time_picker_vibrant_defaults_and_shapes() {
    let cs = light_color_scheme();
    let cell: VibrantCell = Rc::new(RefCell::new(None));
    let c = cell.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            *c.borrow_mut() = Some((
                TimePickerDefaults.vibrant_colors(),
                TimeInputDefaults.colors(),
                TimeInputDefaults.vibrant_colors(),
                TimePickerDefaults.shapes(),
            ));
            ShapedTimePicker(
                remember_time_picker_state(initial_hour = 9, initial_minute = 30, is_24_hour = false),
                TimePickerDefaults.shapes(),
                layout_type = TimePickerLayoutType::Vertical,
            );
        }),
        IntSize::new(500, 900),
    );
    let (vibrant, input, vibrant_input, shapes) = cell.borrow().clone().unwrap();
    assert_eq!(
        (vibrant.clock_dial_color, vibrant.container_color, vibrant.time_selector_selected_content_color),
        (cs.surface_container_lowest, cs.surface_container, cs.primary)
    );
    assert_eq!(
        (vibrant.period_selector_container_color, vibrant.time_selector_content_color),
        (cs.surface_container_lowest, cs.on_surface)
    );
    // The input's fields: outlined text fields of the time selector tokens' colors.
    assert_eq!(input.time_text_field_colors.focused_container_color, cs.primary_container);
    assert_eq!(input.time_text_field_colors.unfocused_container_color, cs.surface_container_highest);
    assert_eq!(input.time_text_field_colors.focused_indicator_color, cs.outline);
    assert_eq!(vibrant_input.time_text_field_colors.focused_indicator_color, cs.primary);
    assert_eq!(vibrant_input.time_text_field_colors.unfocused_indicator_color, Color::Transparent);
    assert_eq!(vibrant_input.container_color, cs.surface_container);
    let copied = named_args!(vibrant_input.copy(container_color = Color::Unspecified, time_text_field_colors = None));
    assert_eq!(copied, vibrant_input);
    assert_eq!(shapes, named_args!(shapes.copy(time_field_shape = None)));
    // The vibrant boxes: 100 by 120 dp, AM beside them; the selected one outlined in the primary color.
    let hour = described(&rule, "Select hour");
    assert!(near(hour.width(), 100.0, 0.5) && near(hour.height(), 120.0, 0.5), "{hour:?}");
    let am = text_bounds(&rule, "AM");
    assert!(am.left > hour.right, "{am:?}");
    let canvas = rule.draw();
    assert!(canvas.rect_colors.contains(&cs.primary));

    // The flag off: the old toggle's colors (transparent, the tertiary container's).
    KompozMaterial3Flags::set_is_updated_timepicker_toggle_enabled(false);
    let old: ColorsCell = Rc::new(RefCell::new(None));
    let o = old.clone();
    let _rule = KompozTestRule::new(kompozable_lambda!(move || {
        *o.borrow_mut() = Some(TimePickerDefaults.colors());
    }));
    KompozMaterial3Flags::set_is_updated_timepicker_toggle_enabled(true);
    let old = old.borrow().unwrap();
    assert_eq!(
        (old.period_selector_container_color, old.period_selector_selected_container_color),
        (Color::Transparent, cs.tertiary_container)
    );
}
