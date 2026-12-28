//! The dialog: switching modes and confirming, its layout and defaults, the vibrant dialog and the scroll mode.

use super::*;

/// The dialog: a title, the buttons, a mode toggle of the app's own switching between the dial and the input
/// (24 hours, as Turkish's clock).
pub(crate) fn time_picker_dialog_switches_modes_and_confirms() {
    let open = mutable_state_of(true);
    let confirmed: Rc<RefCell<Option<(i32, i32)>>> = Rc::new(RefCell::new(None));
    let (o, c) = (open.clone(), confirmed.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let (o, c) = (o.clone(), c.clone());
            Turkish(move || {
                if !o.get() {
                    return;
                }
                let s = remember_time_picker_state(initial_hour = 8, initial_minute = 15);
                let typing = remember(|| mutable_state_of(false));
                let (o1, o2, o3, c, s1, s2, t1, t2) =
                    (o.clone(), o.clone(), o.clone(), c.clone(), s.clone(), s.clone(), typing.clone(), typing.clone());
                TimePickerDialog(
                    move || o1.set(false),
                    move || {
                        let (o, c, s) = (o2.clone(), c.clone(), s1.clone());
                        TextButton(
                            move || {
                                *c.borrow_mut() = Some((s.hour(), s.minute()));
                                o.set(false);
                            },
                            content = || Text("Tamam"),
                        );
                    },
                    || Text("Saat seçin"),
                    dismiss_button = Some(Rc::new(move || {
                        let o = o3.clone();
                        TextButton(move || o.set(false), content = || Text("İptal"));
                    })),
                    mode_toggle_button = Some(Rc::new(move || {
                        let t = t1.clone();
                        let shown = t.get();
                        IconButton(
                            move || t.set(!t.get()),
                            content = move || {
                                let icon = if shown { Icons::Filled::Schedule() } else { Icons::Filled::Keyboard() };
                                VectorIcon(icon, Some("Mod".into()));
                            },
                        );
                    })),
                    content = move || {
                        if t2.get() {
                            TimeInput(s2.clone());
                        } else {
                            TimePicker(s2.clone(), layout_type = TimePickerLayoutType::Vertical);
                        }
                    },
                );
            });
        }),
        IntSize::new(400, 800),
    );
    assert!(exists_text(&rule, "Saat seçin") && exists_described(&rule, "12 saat"));
    rule.on_node_with_content_description("20 saat").perform_click();
    settle(&rule);
    rule.on_node_with_content_description("Mod").perform_click();
    settle(&rule);
    assert!(!exists_described(&rule, "12 saat"));
    assert!(drawn(&rule).contains("Dakika") && exists_text(&rule, "20"));
    rule.on_node_with_text("Tamam").perform_click();
    rule.wait_for_idle();
    assert_eq!(*confirmed.borrow(), Some((20, 15)));
    assert!(!open.peek() && rule.host().overlay_count() == 0);
}

pub(crate) type DialogDefaults = Rc<RefCell<Option<(std::sync::Arc<dyn Shape>, Color)>>>;

/// The dialog's layout (portrait: the title 24 dp in, the content centered under it, the buttons under that;
/// landscape — a side-by-side dial —: the content 24 dp in, the title at the top start), its defaults, the title and
/// the display mode toggle by mode.
pub(crate) fn time_picker_dialog_lays_out_and_has_its_defaults() {
    let horizontal = mutable_state_of(false);
    let mode = mutable_state_of(TimePickerDisplayMode::Picker);
    let defaults: DialogDefaults = Rc::new(RefCell::new(None));
    let (h, m, d) = (horizontal.clone(), mode.clone(), defaults.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            *d.borrow_mut() = Some((TimePickerDialogDefaults.shape(), TimePickerDialogDefaults.container_color()));
            let (h, m, m2) = (h.clone(), m.clone(), m.clone());
            TimePickerDialog(
                || {},
                || TextButton(|| {}, content = || Text("OK")),
                move || TimePickerDialogDefaults.Title(m.get(), modifier = Modifier.test_tag("title")),
                modifier = Modifier.test_tag("dialog"),
                mode_toggle_button = Some(Rc::new(move || {
                    let m = m2.clone();
                    let shown = m.get();
                    TimePickerDialogDefaults.DisplayModeToggle(
                        move || {
                            m.set(if m.get() == TimePickerDisplayMode::Picker {
                                TimePickerDisplayMode::Input
                            } else {
                                TimePickerDisplayMode::Picker
                            })
                        },
                        shown,
                    );
                })),
                content = move || {
                    TimePicker(
                        remember_time_picker_state(initial_hour = 9, initial_minute = 30, is_24_hour = false),
                        modifier = Modifier.test_tag("picker"),
                        layout_type =
                            if h.get() { TimePickerLayoutType::Horizontal } else { TimePickerLayoutType::Vertical },
                    );
                },
            );
        }),
        IntSize::new(800, 1000),
    );
    let cs = light_color_scheme();
    let (shape, color) = defaults.borrow().clone().unwrap();
    assert!(shape == RoundedCornerShape(Dp(28.0)) && color == cs.surface_container_high);
    assert_eq!(TimePickerDialogDefaults::MinHeightForTimePicker, Dp(300.0));
    let bounds = |tag: &str| rule.on_node_with_tag(tag).get_unclipped_bounds_in_root();
    let (dialog, title, picker, ok) = (bounds("dialog"), bounds("title"), bounds("picker"), text_bounds(&rule, "OK"));
    assert!(near(title.left - dialog.left, 24.0, 0.5) && near(title.top - dialog.top, 24.0, 0.5), "{title:?}");
    assert!(near(dialog.width(), picker.width() + 48.0, 0.5), "{dialog:?} {picker:?}");
    assert!(
        near(picker.center().x, dialog.center().x, 0.5) && picker.top >= title.bottom - 0.5,
        "{picker:?} {dialog:?} {title:?}"
    );
    assert!(ok.top >= picker.bottom - 0.5 && ok.bottom <= dialog.bottom - 24.0 + 0.5, "{ok:?} {dialog:?}");
    assert!(exists_text(&rule, "Select Time") && exists_described(&rule, "Switch to text input mode"));
    rule.on_node_with_content_description("Switch to text input mode").perform_click();
    rule.wait_for_idle();
    assert!(exists_text(&rule, "Enter Time") && exists_described(&rule, "Switch to clock mode"));
    // Landscape: a side-by-side picker, wider than tall.
    horizontal.set(true);
    rule.wait_for_idle();
    let (dialog, title, picker) = (bounds("dialog"), bounds("title"), bounds("picker"));
    assert!(picker.width() > picker.height());
    assert!(near(picker.left - dialog.left, 24.0, 0.5) && near(title.left - dialog.left, 24.0, 0.5), "{picker:?}");
    assert!(near(title.top - dialog.top, 24.0, 0.5));
}

/// The vibrant dialog: no title of its own, the content above the buttons; its defaults (the surface container, the
/// extra large corners); the scroll mode's title and toggle.
pub(crate) fn vibrant_time_picker_dialog_and_scroll_mode() {
    let cs = light_color_scheme();
    let defaults: DialogDefaults = Rc::new(RefCell::new(None));
    let d = defaults.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            *d.borrow_mut() =
                Some((TimePickerDialogDefaults.vibrant_shape(), TimePickerDialogDefaults.vibrant_container_color()));
            let mode = remember(|| mutable_state_of(TimePickerDisplayMode::Scroll));
            let m = mode.clone();
            VibrantTimePickerDialog(
                || {},
                || TextButton(|| {}, content = || Text("OK")),
                mode_toggle_button = Some(Rc::new(move || {
                    let m2 = m.clone();
                    TimePickerDialogDefaults.ScrollDisplayModeToggle(
                        move || {
                            m2.set(if m2.get() == TimePickerDisplayMode::Scroll {
                                TimePickerDisplayMode::Input
                            } else {
                                TimePickerDisplayMode::Scroll
                            })
                        },
                        m.get(),
                    );
                })),
                content = move || {
                    TimePickerDialogDefaults.Title(mode.get(), modifier = Modifier.test_tag("title"));
                    Box(modifier = Modifier.size_wh(Dp(200.0), Dp(100.0)).test_tag("content"));
                },
            );
        }),
        IntSize::new(600, 800),
    );
    let (shape, color) = defaults.borrow().clone().unwrap();
    assert_eq!(color, cs.surface_container);
    assert!(shape == (std::sync::Arc::new(ShapeDefaults::ExtraLarge()) as std::sync::Arc<dyn Shape>));
    rule.on_node_with_text("Select Time").assert_exists();
    let title = rule.on_node_with_tag("title").get_unclipped_bounds_in_root();
    let ok = text_bounds(&rule, "OK");
    let content = rule.on_node_with_tag("content").get_unclipped_bounds_in_root();
    assert!(ok.top >= content.bottom + 12.0 && content.top >= title.bottom, "{title:?} {content:?} {ok:?}");
    rule.on_node_with_content_description("Switch to text input mode").perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("Enter Time").assert_exists();
    rule.on_node_with_content_description("Switch to scroll mode").assert_exists();
    assert_eq!(format!("{}", TimePickerDisplayMode::Scroll), "Scroll");
}
