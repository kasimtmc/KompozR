//! compose-ratingbar's RatingBar: the C++ Kompoz's test by name (kompoz_tests.cpp).

#![allow(non_snake_case)]

#[path = "../../kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_ratingbar::*;
use kompoz_runtime::*;
use kompoz_test::KompozTestRule;
use kompoz_ui::input::PointerType;
use kompoz_ui::platform::LocalLayoutDirection;
use kompoz_ui::semantics::{ProgressBarRangeInfo, SemanticsAction, SemanticsActions, SemanticsProperties};
use kompoz_ui::*;
use std::cell::RefCell;
use std::rc::Rc;

tests!(rating_bar_rates_by_presses_and_drags_and_shows_fractions);

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

fn tap_at(rule: &KompozTestRule, p: Offset) {
    rule.host().pointer_down(p, -1, 0, PointerType::Touch);
    rule.advance_frame();
    rule.host().pointer_up(p, -1, 0);
    rule.advance_frame();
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

#[derive(Clone, PartialEq)]
struct Options {
    step_size: StepSize,
    is_indicator: bool,
    hide_inactive_stars: bool,
}

fn rating_bar_rates_by_presses_and_drags_and_shows_fractions() {
    // compose-ratingbar's star slots: 32 dp stars, 6 dp on each side between them, 44 dp a slot.
    assert!(
        calculate_stars(0.0, 6.0, 5, StepSize::ONE, 32.0) == 0.0
            && calculate_stars(10.0, 6.0, 5, StepSize::ONE, 32.0) == 1.0
            && calculate_stars(50.0, 6.0, 5, StepSize::ONE, 32.0) == 2.0
            && calculate_stars(50.0, 6.0, 5, StepSize::HALF, 32.0) == 1.5
            && calculate_stars(70.0, 6.0, 5, StepSize::HALF, 32.0) == 2.0
            && calculate_stars(219.0, 6.0, 5, StepSize::ONE, 32.0) == 5.0
    );
    // Its colors (amber, at 40% when inactive; gray outlines).
    let fill = named_args!(RatingBarStyle.Fill());
    let stroke = named_args!(RatingBarStyle.Stroke());
    assert!(
        fill.active_color() == Color::from_argb(0xFFFFCA00)
            && fill.in_active_color() == Some(Color::from_argb(0x66FFCA00))
            && stroke.stroke_color() == Some(Color::from_argb(0xFF888888))
            && RatingBarStyle::Default == stroke
    );
    let rating = mutable_state_of(0.0f32);
    let changed = Rc::new(RefCell::new(Vec::<f32>::new()));
    let options =
        mutable_state_of(Options { step_size: StepSize::ONE, is_indicator: false, hide_inactive_stars: false });
    let rtl = mutable_state_of(false);
    let (r, c, o, l) = (rating.clone(), changed.clone(), options.clone(), rtl.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let (r, r2, c, o) = (r.clone(), r.clone(), c.clone(), o.get());
            let direction = if l.get() { LayoutDirection::Rtl } else { LayoutDirection::Ltr };
            KompozitionLocalProvider(&[LocalLayoutDirection.provides(direction)], move || {
                let (r, r2, c, o) = (r.clone(), r2.clone(), c.clone(), o.clone());
                Box(
                    modifier = Modifier.fill_max_width(),
                    content = move || {
                        let (r2, c) = (r2.clone(), c.clone());
                        RatingBar(
                            r.get(),
                            modifier = Modifier.test_tag("puan"),
                            step_size = o.step_size,
                            is_indicator = o.is_indicator,
                            hide_inactive_stars = o.hide_inactive_stars,
                            on_value_change = move |v| r2.set(v),
                            on_rating_changed = move |v| c.borrow_mut().push(v),
                        );
                    },
                );
            });
        }),
        IntSize::new(400, 800),
    );
    let bounds = || rule.on_node_with_tag("puan").get_bounds_in_root();
    assert!(near(bounds().width(), 5.0 * 32.0 + 8.0 * 6.0), "{:?}", bounds());
    assert_eq!(rule.on_all_nodes_with_tag("RatingStar").fetch_semantics_nodes().len(), 5);
    // A press: that star, at once; let go: reported.
    rule.host().pointer_down(Offset::new(50.0, 16.0), -1, 0, PointerType::Touch);
    rule.advance_frame();
    assert!(rating.get() == 2.0 && changed.borrow().is_empty(), "{}", rating.get());
    rule.host().pointer_up(Offset::new(50.0, 16.0), -1, 0);
    rule.wait_for_idle();
    assert_eq!(*changed.borrow(), [2.0]);
    // A drag across: the rating follows it; reported once, where it ended.
    slow_drag(&rule, Offset::new(10.0, 16.0), Offset::new(200.0, 16.0));
    assert!(rating.get() == 5.0 && changed.borrow().len() == 2 && *changed.borrow().last().unwrap() == 5.0);
    // By halves.
    options.set(Options { step_size: StepSize::HALF, is_indicator: false, hide_inactive_stars: false });
    rule.wait_for_idle();
    rule.on_node_with_tag("puan").perform_click(); // (its middle: 104 dp, the third star's first half)
    assert!(rating.get() == 2.5 && *changed.borrow().last().unwrap() == 2.5, "{}", rating.get());
    // To accessibility services: a slider of 0 to 5 by halves, set to the nearest half (as Compose's Slider: no
    // role of its own, its range and its set-progress action; the C++ Kompoz gave it a Slider role Compose lacks).
    let node = rule.on_node_with_tag("puan").fetch_semantics_node();
    let config = node.config();
    assert_eq!(config.get(SemanticsProperties::Role), None);
    assert_eq!(config.get(SemanticsProperties::StateDescription).as_deref(), Some("2.5 / 5"));
    let info: Option<ProgressBarRangeInfo> = config.get(SemanticsProperties::ProgressBarRangeInfo);
    assert!(info.is_some_and(|i| *i.range.end() == 5.0 && i.steps == 9));
    assert!(config.contains(SemanticsActions::SetProgress));
    assert!(rule.host().perform_semantics_action(node.id(), SemanticsAction::SetProgress(3.4)));
    assert!(rating.get() == 3.5 && *changed.borrow().last().unwrap() == 3.5);
    // Right to left: the first star at the right.
    rtl.set(true);
    rule.wait_for_idle();
    let right = bounds().right;
    tap_at(&rule, Offset::new(right - 10.0, 16.0)); // (the first star's first half, by halves)
    rule.wait_for_idle();
    assert!(rating.get() == 0.5 && *changed.borrow().last().unwrap() == 0.5, "{}", rating.get());
    tap_at(&rule, Offset::new(right - 30.0, 16.0));
    rule.wait_for_idle();
    assert!(rating.get() == 1.0 && *changed.borrow().last().unwrap() == 1.0);
    rtl.set(false);
    // An indicator shows a fraction of a star and can't be changed; hiding the inactive stars leaves only those
    // with some of the rating.
    rating.set(3.3);
    options.set(Options { step_size: StepSize::ONE, is_indicator: true, hide_inactive_stars: false });
    rule.wait_for_idle();
    let before = changed.borrow().len();
    tap_at(&rule, Offset::new(10.0, 16.0));
    rule.wait_for_idle();
    assert!(rating.get() == 3.3 && changed.borrow().len() == before);
    let config = rule.on_node_with_tag("puan").fetch_semantics_node().config().clone();
    assert_eq!(config.get(SemanticsProperties::Role), None);
    assert_eq!(config.get(SemanticsProperties::StateDescription).as_deref(), Some("3.3 / 5"));
    assert!(!config.contains(SemanticsActions::SetProgress));
    options.set(Options { step_size: StepSize::ONE, is_indicator: false, hide_inactive_stars: true });
    rule.wait_for_idle();
    assert_eq!(rule.on_all_nodes_with_tag("RatingStar").fetch_semantics_nodes().len(), 4);
}
