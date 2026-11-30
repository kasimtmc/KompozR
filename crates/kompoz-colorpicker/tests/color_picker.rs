//! colorpicker-compose's pickers and sliders: the C++ Kompoz's test by name (kompoz_tests_more.cpp).

#![allow(non_snake_case)]

#[path = "../../kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_colorpicker::detail::{hex_code, to_hsv};
use kompoz_colorpicker::*;
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_runtime::*;
use kompoz_test::KompozTestRule;
use kompoz_ui::input::PointerType;
use kompoz_ui::*;
use std::cell::RefCell;
use std::rc::Rc;

tests!(color_picker_picks_from_the_wheel_and_the_sliders);

fn near(a: f32, b: f32, tolerance: f32) -> bool {
    (a - b).abs() <= tolerance
}

fn tap(rule: &KompozTestRule, p: Offset) {
    rule.host().pointer_down(p, -1, 0, PointerType::Touch);
    rule.advance_frame();
    rule.host().pointer_up(p, -1, 0);
    rule.wait_for_idle();
}

/// C++'s `slowDrag`: a finger drag in 10 moves that holds still before lifting.
fn slow_drag(rule: &KompozTestRule, from: Offset, to: Offset) {
    rule.host().pointer_down(from, -1, 0, PointerType::Touch);
    for i in 1..=10 {
        rule.advance_frame();
        let t = i as f32 / 10.0;
        rule.host().pointer_move(Offset::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t), -1, 0);
    }
    rule.main_clock().advance_time_by(200);
    rule.host().pointer_up(to, -1, 0);
    rule.advance_frame();
}

fn color_picker_picks_from_the_wheel_and_the_sliders() {
    assert_eq!(hex_code(Color::Red), "ffff0000");
    assert_eq!(hex_code(Color::from_argb(0x80123456)), "80123456");
    let hsv = to_hsv(Color::hsv(200.0, 0.5, 0.8, 1.0));
    assert!(near(hsv[0], 200.0, 0.5) && near(hsv[1], 0.5, 0.01) && near(hsv[2], 0.8, 0.01), "{hsv:?}");
    let controller: Rc<RefCell<Option<ColorPickerController>>> = Rc::new(RefCell::new(None));
    let changes = Rc::new(RefCell::new(Vec::<ColorEnvelope>::new()));
    let finished = Rc::new(RefCell::new(Vec::<ColorEnvelope>::new()));
    let with_alpha = mutable_state_of(true);
    let (k, ch, fi, wa) = (controller.clone(), changes.clone(), finished.clone(), with_alpha.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let c = remember_color_picker_controller();
            *k.borrow_mut() = Some(c.clone());
            let (ch, fi, wa) = (ch.clone(), fi.clone(), wa.clone());
            Column(
                content = move || {
                    let (ch, fi) = (ch.clone(), fi.clone());
                    HsvColorPicker(
                        modifier = Modifier.size(Dp(200.0)),
                        controller = c.clone(),
                        on_color_changed = Some(Rc::new(move |e: &ColorEnvelope| ch.borrow_mut().push(e.clone()))
                            as Rc<dyn Fn(&ColorEnvelope)>),
                        on_color_picking_finished =
                            Some(Rc::new(move |e: &ColorEnvelope| fi.borrow_mut().push(e.clone()))
                                as Rc<dyn Fn(&ColorEnvelope)>),
                    );
                    BrightnessSlider(
                        modifier = Modifier.width(Dp(200.0)).height(Dp(30.0)).test_tag("parlaklık"),
                        controller = c.clone(),
                    );
                    if wa.get() {
                        AlphaSlider(modifier = Modifier.width(Dp(200.0)).height(Dp(30.0)), controller = c.clone());
                    }
                    HueSlider(
                        modifier = Modifier.width(Dp(200.0)).height(Dp(30.0)).test_tag("ton"),
                        controller = c.clone(),
                    );
                    AlphaTile(modifier = Modifier.size(Dp(40.0)), controller = Some(c.clone()));
                },
            );
        }),
        IntSize::new(400, 800),
    );
    let c = controller.borrow().clone().expect("composed");
    // At first the middle: white.
    assert!(near(c.selected_point().x, 100.0, 0.01) && near(c.selected_point().y, 100.0, 0.01));
    assert_eq!(c.selected_color(), Color::hsv(0.0, 0.0, 1.0, 1.0));
    // A tap 90 dp right of the middle: hue 0 (red) at 90% saturation, reported as a tap.
    tap(&rule, Offset::new(190.0, 100.0));
    let picked = c.selected_color();
    assert!(near(picked.red(), 1.0, 0.01) && near(picked.green(), 0.1, 0.01) && near(picked.blue(), 0.1, 0.01));
    {
        let f = finished.borrow();
        assert!(f.last().is_some_and(|e| e.source == ColorChangeSource::Tap && e.from_user));
        let ch = changes.borrow();
        assert!(ch.last().is_some_and(|e| e.color == picked && e.hex_code == hex_code(picked)), "{ch:?}");
    }
    // Beyond the rim: kept on it (full saturation), the angle as it was (below the middle: hue 270).
    slow_drag(&rule, Offset::new(100.0, 150.0), Offset::new(100.0, 260.0));
    rule.wait_for_idle();
    assert!(
        near(c.selected_point().x, 100.0, 0.5)
            && near(c.selected_point().y, 200.0, 0.5)
            && near(to_hsv(c.selected_color())[0], 270.0, 1.0),
        "{:?} {:?}",
        c.selected_point(),
        c.selected_color()
    );
    assert_eq!(finished.borrow().last().map(|e| e.source), Some(ColorChangeSource::Drag));
    // By color: blue's point (hue 240 at full saturation); the brightness slider halves it.
    c.select_by_color(Color::Blue, false);
    rule.wait_for_idle();
    assert!(
        near(c.selected_point().x, 50.0, 0.5) && near(c.selected_point().y, 186.6, 0.5),
        "{:?}",
        c.selected_point()
    );
    assert_eq!(c.selected_color(), Color::Blue);
    kompoz_runtime::named_args!(c.set_brightness(0.5, false, source = ColorChangeSource::Programmatic));
    assert_eq!(c.selected_color(), Color::hsv(240.0, 1.0, 0.5, 1.0));
    // A tap at the brightness slider's start (its thumb's 12 dp inset): black.
    let bright = rule.on_node_with_tag("parlaklık").get_bounds_in_root();
    tap(&rule, Offset::new(bright.left + 12.0, bright.top + 15.0));
    assert!(near(to_hsv(c.selected_color())[2], 0.0, 0.01));
    kompoz_runtime::named_args!(c.set_brightness(1.0, false, source = ColorChangeSource::Programmatic));
    // Alpha, while an alpha slider is there; back to opaque once it goes.
    kompoz_runtime::named_args!(c.set_alpha(0.5, false, source = ColorChangeSource::Programmatic));
    assert!(near(c.selected_color().alpha(), 0.5, 0.01));
    with_alpha.set(false);
    rule.wait_for_idle();
    assert!(near(c.selected_color().alpha(), 1.0, 0.01));
    // The hue slider's middle: cyan.
    let hue = rule.on_node_with_tag("ton").get_bounds_in_root();
    tap(&rule, Offset::new(hue.left + hue.width() / 2.0, hue.top + 15.0));
    let color = c.selected_color();
    assert!(near(to_hsv(color)[0], 180.0, 1.0) && near(color.green(), 1.0, 0.01) && near(color.red(), 0.0, 0.01));
    // Not enabled: nothing changes.
    c.set_enabled(false);
    let before = c.selected_color();
    c.select_by_color(Color::Red, false);
    assert_eq!(c.selected_color(), before);
}
