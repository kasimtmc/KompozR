//! Compose Multiplatform's SplitPane: the C++ Kompoz's tests by name (kompoz_tests.cpp, "Split panes").

#![allow(non_snake_case)]

#[path = "../../kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_runtime::*;
use kompoz_splitpane::*;
use kompoz_test::KompozTestRule;
use kompoz_ui::input::{Key, KeyModifiers, PointerType};
use kompoz_ui::platform::LocalLayoutDirection;
use kompoz_ui::semantics::{SemanticsActions, SemanticsProperties};
use kompoz_ui::*;

tests!(
    split_pane_shares_the_room_and_the_handle_moves_it,
    split_pane_keys_accessibility_vertical_and_right_to_left,
    split_pane_state_is_saved,
);

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1.0 // (whole pixels here: C++'s were floats)
}

fn bounds(rule: &KompozTestRule, tag: &str) -> Rect {
    rule.on_node_with_tag(tag).get_bounds_in_root()
}

/// C++'s `rule.swipe`: a finger from `from` to `to`, one move a frame, let go, settled.
fn swipe(rule: &KompozTestRule, from: Offset, to: Offset) {
    let h = rule.host();
    h.pointer_down(from, -1, 0, PointerType::Touch);
    for i in 1..=10 {
        rule.advance_frame();
        h.pointer_move(from + (to - from) * (i as f32 / 10.0), -1, 0);
    }
    h.pointer_up(to, -1, 0);
    rule.wait_for_idle();
}

fn split_pane_shares_the_room_and_the_handle_moves_it() {
    let state = SplitPaneState::new(0.25, true);
    let s = state.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            HorizontalSplitPane(
                modifier = Modifier.size_wh(400.dp(), 300.dp()),
                split_pane_state = Some(s.clone()),
                content = |p: &mut SplitPaneScope| {
                    named_args!(p.first(
                        min_size = 50.dp(),
                        content = || Box(modifier = Modifier.fill_max_size().test_tag("sol"))
                    ));
                    named_args!(p.second(
                        min_size = 100.dp(),
                        content = || Box(modifier = Modifier.fill_max_size().test_tag("sağ"))
                    ));
                },
            );
        }),
        IntSize::new(400, 300),
    );
    // Room for the splitter (a 1 dp line): from 50 to 400 - 100 - 1 = 299; a quarter of the way.
    let at = 50.0 + 249.0 * 0.25;
    assert!(near(bounds(&rule, "sol").width(), at) && near(bounds(&rule, "sağ").left, at + 1.0));
    assert!(near(bounds(&rule, "sağ").width(), 400.0 - at - 1.0));
    // The handle over the line (24 dp: no fine pointer), dragged 100 dp right (less the touch slop).
    let at = bounds(&rule, "sol").width();
    swipe(&rule, Offset::new(at + 0.5, 150.0), Offset::new(at + 100.5, 150.0));
    let moved = bounds(&rule, "sol").width();
    assert!(moved > at + 85.0 && moved <= at + 101.0, "{moved}");
    assert!((state.position_percentage() - (moved - 50.0) / 249.0).abs() < 0.01);
    swipe(&rule, Offset::new(moved + 0.5, 150.0), Offset::new(399.0, 150.0)); // as far as the second pane's least
    assert!(near(bounds(&rule, "sol").width(), 299.0) && near(bounds(&rule, "sağ").width(), 100.0));
    assert!((state.position_percentage() - 1.0).abs() < 1e-4);
    state.set_position_percentage(0.0); // from code
    rule.wait_for_idle();
    assert!(near(bounds(&rule, "sol").width(), 50.0));
    state.set_move_enabled(false);
    rule.wait_for_idle();
    swipe(&rule, Offset::new(50.5, 150.0), Offset::new(200.0, 150.0));
    assert!(near(bounds(&rule, "sol").width(), 50.0)); // not moved by the user
}

fn split_pane_keys_accessibility_vertical_and_right_to_left() {
    let (down, across) = (SplitPaneState::new(0.5, true), SplitPaneState::new(0.0, true));
    let (d, a) = (down.clone(), across.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let (d, a) = (d.clone(), a.clone());
            Column(
                modifier = Modifier.fill_max_size(),
                content = move || {
                    VerticalSplitPane(
                        modifier = Modifier.size_wh(200.dp(), 300.dp()),
                        split_pane_state = Some(d.clone()),
                        content = |p: &mut SplitPaneScope| {
                            p.first(|| Box(modifier = Modifier.fill_max_size().test_tag("üst")));
                            p.second(|| Box(modifier = Modifier.fill_max_size().test_tag("alt")));
                            p.splitter(|s: &mut SplitterScope| {
                                s.visible_part(|| Box(modifier = Modifier.height(4.dp()).fill_max_width()));
                                named_args!(s.handle(
                                    alignment = SplitterHandleAlignment::AFTER,
                                    content = || {
                                        Box(modifier = Modifier
                                            .mark_as_handle()
                                            .height(10.dp())
                                            .fill_max_width()
                                            .test_tag("tutamak"))
                                    }
                                ));
                            });
                        },
                    );
                    let a = a.clone();
                    KompozitionLocalProvider(&[LocalLayoutDirection.provides(LayoutDirection::Rtl)], move || {
                        HorizontalSplitPane(
                            modifier = Modifier.size_wh(400.dp(), 100.dp()),
                            split_pane_state = Some(a.clone()),
                            content = |p: &mut SplitPaneScope| {
                                named_args!(p.first(
                                    min_size = 100.dp(),
                                    content = || Box(modifier = Modifier.fill_max_size().test_tag("baş"))
                                ));
                                p.second(|| Box(modifier = Modifier.fill_max_size().test_tag("son")));
                            },
                        );
                    });
                },
            );
        }),
        IntSize::new(400, 800),
    );
    // Vertical: the first above, room 0..296, half way; the handle after the 4 dp line.
    assert!(near(bounds(&rule, "üst").height(), 148.0) && near(bounds(&rule, "alt").top, 152.0));
    assert!(near(bounds(&rule, "tutamak").top, 152.0));
    // Right to left: the first pane at the right, at its least (100).
    assert!(near(bounds(&rule, "baş").left, 300.0) && near(bounds(&rule, "son").width(), 299.0));
    // The keyboard: Tab to the first handle, then Down moves it 16 dp, Shift+Down 64, Home to the top.
    let host = rule.host();
    host.key_down(Key::Tab, KeyModifiers::None);
    host.key_up(Key::Tab, KeyModifiers::None);
    host.key_down(Key::DirectionDown, KeyModifiers::None);
    rule.wait_for_idle();
    assert!(near(bounds(&rule, "üst").height(), 164.0), "{}", bounds(&rule, "üst").height());
    host.key_down(Key::DirectionDown, KeyModifiers::Shift);
    rule.wait_for_idle();
    assert!(near(bounds(&rule, "üst").height(), 228.0));
    host.key_down(Key::MoveHome, KeyModifiers::None);
    rule.wait_for_idle();
    assert!(near(bounds(&rule, "üst").height(), 0.0));
    // Accessibility services: a slider of the place, set from them.
    let node = rule.on_node_with_tag("tutamak");
    let config = node.fetch_semantics_node().config();
    assert!(config.get(SemanticsActions::SetProgress).is_some());
    assert!(config.get(SemanticsProperties::ProgressBarRangeInfo).is_some());
    node.perform_semantics_action_with(SemanticsActions::SetProgress, |f| {
        f(0.75);
    });
    assert!(near(bounds(&rule, "üst").height(), 222.0));
    // Right to left, dragged left (towards the second pane, at the left): the first one grows.
    swipe(&rule, Offset::new(299.5, 350.0), Offset::new(199.5, 350.0));
    assert!(bounds(&rule, "baş").width() > 180.0, "{}", bounds(&rule, "baş").width());
}

fn split_pane_state_is_saved() {
    let state = SplitPaneState::new(0.4, false);
    let saved = state.save();
    let back = SplitPaneState::restore(&saved).expect("restored");
    assert!((back.position_percentage() - 0.4).abs() < 1e-6 && !back.move_enabled());
}
