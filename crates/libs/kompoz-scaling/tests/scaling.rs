//! Smooth scaling at several window sizes (320, 600, 840 and 1280 dp): fluid values, size classes with hysteresis,
//! AdaptiveRow's overflow policies, reflow animations, the window's least size, the scrolling fallback, readable
//! widths and target sizes.

#![allow(non_snake_case, non_upper_case_globals)]

#[path = "../../../core/kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_material3_adaptive::WindowSizeClass;
use kompoz_runtime::*;
use kompoz_scaling::prelude::*;
use kompoz_test::KompozTestRule;
use kompoz_ui::platform::{LocalDensity, PlatformCallbacks};
use kompoz_ui::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

tests!(
    fluid_values_follow_the_window_between_their_ends,
    fluid_text_keeps_its_floor_and_the_font_scale_on_top,
    size_classes_go_back_down_only_past_the_margin,
    the_window_in_dp_follows_the_density,
    a_wrapping_row_wraps_at_every_width,
    a_row_hiding_by_priority_keeps_what_matters,
    a_row_with_a_menu_folds_the_rest_into_it,
    a_scrolling_row_keeps_one_line,
    a_reflow_glides_and_a_drag_follows_at_once,
    smooth_reflow_glides_on_a_jump_only,
    the_window_gets_the_least_size_its_content_needs,
    content_scrolls_where_the_window_is_smaller_still,
    readable_width_holds_a_line_of_characters,
    targets_follow_the_pointer_in_use,
);

const WIDTHS: [i32; 4] = [320, 600, 840, 1280];

type Seen<T> = Rc<RefCell<Vec<T>>>;

fn last<T: Clone>(seen: &Seen<T>) -> T {
    seen.borrow().last().cloned().expect("composed")
}

fn bounds(rule: &KompozTestRule, tag: &str) -> Rect {
    rule.on_node_with_tag(tag).get_unclipped_bounds_in_root()
}

fn resize(rule: &KompozTestRule, width: i32, height: i32) {
    rule.host().set_viewport_size(IntSize::new(width, height));
    rule.wait_for_idle();
}

fn fluid_values_follow_the_window_between_their_ends() {
    let seen: Seen<(Dp, Dp, Dp)> = Rc::default();
    let s = seen.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            // (outside a SmoothScaling: the standard policy, read from the window)
            let outside = fluid(Dp(8.0), Dp(24.0));
            let s = s.clone();
            SmoothScaling(SmoothScalingDefaults::standard(), Modifier, move || {
                let standard = fluid(Dp(8.0), Dp(24.0));
                let s = s.clone();
                SmoothScaling(SmoothScalingDefaults::dense(), Modifier, move || {
                    s.borrow_mut().push((outside, standard, fluid(Dp(10.0), Dp(30.0))));
                });
            });
        }),
        IntSize::new(320, 600),
    );
    let expect = |w: f32| {
        let standard = 8.0 + 16.0 * ((w - 360.0) / 1080.0).clamp(0.0, 1.0);
        let dense = (10.0 + 20.0 * ((w - 480.0) / 1440.0).clamp(0.0, 1.0)) * 0.8;
        let q = |v: f32| (v * 4.0).round() / 4.0;
        (Dp(q(standard)), Dp(q(standard)), Dp(q(dense)))
    };
    assert_eq!(last(&seen), expect(320.0), "under the range: the least");
    for w in WIDTHS {
        resize(&rule, w, 600);
        assert_eq!(last(&seen), expect(w as f32), "at {w} dp");
    }
    resize(&rule, 2400, 600);
    assert_eq!(last(&seen), (Dp(24.0), Dp(24.0), Dp(24.0)), "over the range: the most");
    // A pixel's change doesn't compose it again (a derived state, to a quarter dp).
    let before = seen.borrow().len();
    resize(&rule, 2401, 600);
    assert_eq!(seen.borrow().len(), before);
}

fn fluid_text_keeps_its_floor_and_the_font_scale_on_top() {
    let seen: Seen<(TextUnit, TextUnit, f32)> = Rc::default();
    let s = seen.clone();
    let scale_state = mutable_state_of(1.0f32);
    let state = scale_state.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let s = s.clone();
            let density = Density::new(1.0, state.get());
            KompozitionLocalProvider(&[LocalDensity.provides(density)], move || {
                let s = s.clone();
                SmoothScaling(SmoothScalingDefaults::standard(), Modifier, move || {
                    let title = fluid_sp(TextUnit::new(18.0, TextUnitType::Sp), TextUnit::new(28.0, TextUnitType::Sp));
                    let small = fluid_sp(TextUnit::new(8.0, TextUnitType::Sp), TextUnit::new(16.0, TextUnitType::Sp));
                    let px = LocalDensity.current().text_to_px(title);
                    s.borrow_mut().push((title, small, px));
                });
            });
        }),
        IntSize::new(900, 600),
    );
    let sp = |v: f32| TextUnit::new(v, TextUnitType::Sp);
    let (title, small, px) = last(&seen);
    // (8 to 16 sp raised to 12 to 16: 14 half way)
    assert_eq!((title, small), (sp(23.0), sp(14.0)));
    assert_eq!(px, 23.0);
    resize(&rule, 320, 600);
    assert_eq!(last(&seen).1, sp(12.0), "the floor: 12 sp");
    // The system's font scale doesn't change the value (it is sp): it multiplies it where it is laid out.
    resize(&rule, 900, 600);
    scale_state.set(2.0);
    rule.wait_for_idle();
    let (title, _, px) = last(&seen);
    assert_eq!((title, px), (sp(23.0), 46.0));
}

fn size_classes_go_back_down_only_past_the_margin() {
    let seen: Seen<WindowSizeClass> = Rc::default();
    let s = seen.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let s = s.clone();
            SmoothScaling(SmoothScalingDefaults::standard(), Modifier, move || {
                s.borrow_mut().push(current_smooth_window_size_class());
            });
        }),
        IntSize::new(320, 600),
    );
    let width = |rule: &KompozTestRule, w: i32| {
        resize(rule, w, 600);
        last(&seen).min_width_dp()
    };
    assert_eq!(last(&seen).min_width_dp(), 0);
    assert_eq!(width(&rule, 600), 600, "up at the breakpoint, as Compose");
    assert_eq!(width(&rule, 590), 600, "not down within the margin");
    assert_eq!(width(&rule, 577), 600);
    assert_eq!(width(&rule, 575), 0, "down past it");
    assert_eq!(width(&rule, 840), 840);
    assert_eq!(width(&rule, 1280), 1200);
    assert_eq!(width(&rule, 1190), 1200);
    assert_eq!(width(&rule, 820), 840);
    assert_eq!(width(&rule, 320), 0);
    // Heights the same way (480, 900).
    resize(&rule, 320, 480);
    assert_eq!(last(&seen).min_height_dp(), 480);
    resize(&rule, 320, 470);
    assert_eq!(last(&seen).min_height_dp(), 480);
    // A breakpoint index of one's own.
    let index: Seen<i32> = Rc::default();
    let i = index.clone();
    let value = mutable_state_of(Dp(100.0));
    let v = value.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        i.borrow_mut().push(remember_breakpoint_index(v.get(), vec![Dp(200.0), Dp(400.0)], hysteresis = Dp(10.0)));
    }));
    for (dp, want) in [(100.0, 0), (200.0, 1), (195.0, 1), (189.0, 0), (450.0, 2), (395.0, 2), (389.0, 1)] {
        value.set(Dp(dp));
        rule.wait_for_idle();
        assert_eq!(last(&index), want, "at {dp} dp");
    }
}

/// The window's size in dp follows the density (the window moved to a screen of another scale, a phone's density
/// told after its first frame): its size class, its fluid values and its info's width — the class worked out anew
/// (the showcase on a 1080 px phone at 2.625 kept the expanded rail of 1080 dp).
fn the_window_in_dp_follows_the_density() {
    let seen: Seen<(i32, Dp, f32)> = Rc::default();
    let s = seen.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let s = s.clone();
            SmoothScaling(SmoothScalingDefaults::standard(), Modifier, move || {
                let class = current_smooth_window_size_class().min_width_dp();
                let width = LocalSmoothScaling.current().map_or(0.0, |i| i.width());
                s.borrow_mut().push((class, fluid(Dp(8.0), Dp(24.0)), width));
            });
        }),
        IntSize::new(1080, 2400),
    );
    assert_eq!(last(&seen), (840, Dp(18.75), 1080.0));
    rule.host().set_density(Density::new(2.625, 1.0));
    rule.wait_for_idle();
    // (411 dp: compact; the fluid value 8 + 16 × 51 / 1080, to a quarter dp)
    assert_eq!(last(&seen), (0, Dp(8.75), 1080.0 / 2.625));
    rule.host().set_density(Density::new(1.0, 1.0));
    rule.wait_for_idle();
    assert_eq!(last(&seen), (840, Dp(18.75), 1080.0));
}

/// An AdaptiveRow of items 100×40 dp tagged "i0"…, as `overflow` says, `priorities` theirs.
#[kompozable]
fn Items(overflow: Overflow, priorities: Vec<i32>, policy: SmoothScalingPolicy) {
    SmoothScaling(policy, Modifier, move || {
        let priorities = priorities.clone();
        AdaptiveRow(
            modifier = Modifier.test_tag("row"),
            overflow = overflow,
            content = move || {
                for (i, p) in priorities.iter().enumerate() {
                    Box(modifier =
                        Modifier.size_wh(Dp(100.0), Dp(40.0)).overflow_priority(*p).test_tag(format!("i{i}")));
                }
            },
        );
    });
}

fn row(overflow: Overflow, priorities: Vec<i32>, viewport: IntSize) -> KompozTestRule {
    KompozTestRule::with_viewport(
        kompozable_lambda!(move || Items(overflow, priorities.clone(), SmoothScalingDefaults::standard())),
        viewport,
    )
}

fn a_wrapping_row_wraps_at_every_width() {
    let rule = row(Overflow::Wrap, vec![0; 5], IntSize::new(320, 600));
    // 100 + 8 + 100 + 8 + 100 = 316: three a line in 320; five in 600 (532); one line from then on.
    for (w, per_line) in [(320, 3), (600, 5), (840, 5), (1280, 5)] {
        resize(&rule, w, 600);
        settle(&rule);
        for i in 0..5 {
            let b = bounds(&rule, &format!("i{i}"));
            let (line, k) = (i / per_line, i % per_line);
            assert_eq!((b.left, b.top), ((k * 108) as f32, (line * 48) as f32), "item {i} at {w} dp");
        }
        let lines = (5 + per_line - 1) / per_line;
        assert_eq!(bounds(&rule, "row").height(), (lines * 40 + (lines - 1) * 8) as f32);
    }
    // At 200 dp: one a line, nothing lost.
    resize(&rule, 200, 600);
    settle(&rule);
    assert_eq!(bounds(&rule, "i4").top, 4.0 * 48.0);
}

fn a_row_hiding_by_priority_keeps_what_matters() {
    let rule = row(Overflow::HideByPriority, vec![0, 3, 1, 2, 0], IntSize::new(1280, 600));
    let shown = |rule: &KompozTestRule| {
        (0..5)
            .filter(|i| {
                rule.on_all_nodes_with_tag(&format!("i{i}")).fetch_semantics_nodes().iter().any(|n| n.is_placed())
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(shown(&rule), vec![0, 1, 2, 3, 4]);
    // 320: three fit (316): the two of priority 0 go, the last of them first.
    resize(&rule, 320, 600);
    settle(&rule);
    assert_eq!(shown(&rule), vec![1, 2, 3]);
    assert_eq!(bounds(&rule, "i1").left, 0.0, "the rest close up");
    resize(&rule, 215, 600);
    settle(&rule);
    assert_eq!(shown(&rule), vec![1, 3]);
    resize(&rule, 600, 600);
    settle(&rule);
    assert_eq!(shown(&rule), vec![0, 1, 2, 3, 4]);
}

fn a_row_with_a_menu_folds_the_rest_into_it() {
    let rule = row(Overflow::Menu, vec![0; 5], IntSize::new(1280, 600));
    let more = || {
        rule.on_all_nodes_with_content_description("More options")
            .fetch_semantics_nodes()
            .iter()
            .filter(|n| n.is_placed())
            .count()
    };
    assert_eq!(more(), 0, "no button while everything fits");
    // 320: the button (48 wide with its target) and the 8 before it leave room for two.
    resize(&rule, 320, 600);
    settle(&rule);
    assert_eq!(more(), 1);
    let placed =
        |tag: &str| rule.on_all_nodes_with_tag(tag).fetch_semantics_nodes().iter().filter(|n| n.is_placed()).count();
    assert_eq!((placed("i0"), placed("i1"), placed("i2"), placed("i4")), (1, 1, 0, 0));
    // Open: the three left out are in the menu.
    rule.on_node_with_content_description("More options").perform_click();
    settle(&rule);
    assert_eq!((placed("i0"), placed("i2"), placed("i3"), placed("i4")), (1, 1, 1, 1));
    // Wide again: back in the row, the menu closed.
    resize(&rule, 1280, 600);
    settle(&rule);
    assert_eq!(more(), 0);
    assert_eq!((placed("i2"), placed("i4")), (1, 1));
}

fn a_scrolling_row_keeps_one_line() {
    let rule = row(Overflow::Scroll, vec![0; 5], IntSize::new(320, 600));
    let b = bounds(&rule, "i4");
    assert_eq!((b.left, b.top), (432.0, 0.0), "one line past the window's edge");
    assert_eq!(bounds(&rule, "row").width(), 320.0);
    rule.on_node_with_tag("row").perform_touch_input(|t| t.swipe_left());
    settle(&rule);
    assert!(bounds(&rule, "i4").right <= 320.0 + 0.5, "scrolled to its end");
}

fn a_reflow_glides_and_a_drag_follows_at_once() {
    let rule = row(Overflow::Wrap, vec![0; 3], IntSize::new(600, 600));
    let clock = rule.main_clock();
    clock.set_auto_advance(false);
    // A drag of the edge that doesn't wrap: there at once.
    rule.host().set_viewport_size(IntSize::new(590, 600));
    clock.advance_time_by_frame();
    assert_eq!(bounds(&rule, "i2").left, 216.0);
    // Narrower than three: the third wraps, gliding from its place to the next line.
    rule.host().set_viewport_size(IntSize::new(300, 600));
    // (the frame it changes in and the one the animation starts in, then two of it)
    for _ in 0..4 {
        clock.advance_time_by_frame();
    }
    let b = bounds(&rule, "i2");
    assert!(b.left > 0.0 && b.left < 216.0 && b.top > 0.0 && b.top < 48.0, "on its way: {b:?}");
    assert_eq!(bounds(&rule, "i0").left, 0.0, "what stays doesn't move");
    clock.set_auto_advance(true);
    settle(&rule);
    let b = bounds(&rule, "i2");
    assert_eq!((b.left, b.top), (0.0, 48.0));
    // Not under a SmoothScaling whose policy reflows: at once.
    let still = SmoothScalingPolicy { reflow: false, ..SmoothScalingDefaults::standard() };
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || Items(Overflow::Wrap, vec![0; 3], still.clone())),
        IntSize::new(600, 600),
    );
    rule.main_clock().set_auto_advance(false);
    rule.host().set_viewport_size(IntSize::new(300, 600));
    rule.main_clock().advance_time_by_frame();
    let b = bounds(&rule, "i2");
    assert_eq!((b.left, b.top), (0.0, 48.0));
}

fn smooth_reflow_glides_on_a_jump_only() {
    // Under each other at a compact width, side by side from medium on: the second box jumps there.
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            SmoothScaling(SmoothScalingDefaults::standard(), Modifier, move || {
                let wide = current_smooth_window_size_class().min_width_dp() >= 600;
                let (x, y) = if wide { (Dp(100.0), Dp(-40.0)) } else { (Dp(0.0), Dp(0.0)) };
                Column(
                    content = move || {
                        Box(modifier = Modifier.smooth_reflow().test_tag("a").size_wh(Dp(100.0), Dp(40.0)));
                        Box(modifier = Modifier.offset(x, y).smooth_reflow().test_tag("b").size_wh(Dp(100.0), Dp(40.0)));
                    },
                );
            });
        }),
        IntSize::new(580, 600),
    );
    assert_eq!(bounds(&rule, "b").top, 40.0);
    let clock = rule.main_clock();
    clock.set_auto_advance(false);
    // A drag of the edge (10 dp) across the breakpoint: the box moves 100 dp, a jump.
    rule.host().set_viewport_size(IntSize::new(590, 600));
    clock.advance_time_by_frame();
    rule.host().set_viewport_size(IntSize::new(600, 600));
    for _ in 0..4 {
        clock.advance_time_by_frame();
    }
    let b = bounds(&rule, "b");
    assert!(b.left > 0.0 && b.left < 100.0 && b.top > 0.0 && b.top < 40.0, "on its way: {b:?}");
    assert_eq!(bounds(&rule, "a").left, 0.0, "what stays doesn't move");
    clock.set_auto_advance(true);
    settle(&rule);
    let b = bounds(&rule, "b");
    assert_eq!((b.left, b.top), (100.0, 0.0));
    // A layout pinned to the window's end moves with it as much as the window changes (at once, by 300 dp): there
    // at once, no animation.
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            SmoothScaling(SmoothScalingDefaults::standard(), Modifier.fill_max_size(), move || {
                Box(
                    modifier = Modifier.fill_max_size(),
                    content_alignment = Alignment::TopEnd,
                    content = move || {
                        Box(modifier = Modifier.smooth_reflow().test_tag("end").size_wh(Dp(100.0), Dp(40.0)));
                    },
                );
            });
        }),
        IntSize::new(600, 600),
    );
    rule.main_clock().set_auto_advance(false);
    rule.host().set_viewport_size(IntSize::new(300, 600));
    rule.main_clock().advance_time_by_frame();
    assert_eq!(bounds(&rule, "end").left, 200.0);
}

/// The platform's side of the window's least size: what each owner asks for.
#[derive(Default)]
struct MinSizes(RefCell<BTreeMap<u64, IntSize>>);

struct Recorder(Rc<MinSizes>);

impl PlatformCallbacks for Recorder {
    fn set_content_min_size(&self, owner: u64, size: Option<IntSize>) {
        let mut sizes = self.0.0.borrow_mut();
        match size {
            Some(size) => sizes.insert(owner, size),
            None => sizes.remove(&owner),
        };
    }
}

impl MinSizes {
    fn largest(&self) -> Option<IntSize> {
        let sizes = self.0.borrow();
        (!sizes.is_empty()).then(|| {
            IntSize::new(
                sizes.values().map(|s| s.width).max().unwrap_or(0),
                sizes.values().map(|s| s.height).max().unwrap_or(0),
            )
        })
    }
}

fn the_window_gets_the_least_size_its_content_needs() {
    let rule = KompozTestRule::empty_with_viewport(IntSize::new(800, 600));
    let sizes = Rc::new(MinSizes::default());
    rule.host().set_callbacks(Rc::new(Recorder(sizes.clone())));
    let policy = mutable_state_of(SmoothScalingDefaults::standard());
    let shown = mutable_state_of(true);
    let (p, on) = (policy.clone(), shown.clone());
    rule.set_content(kompozable_lambda!(move || {
        if !on.get() {
            return;
        }
        // (a bar of 56 dp around it: the window's chrome to the content)
        let p = p.clone();
        Column(
            content = move || {
                Box(modifier = Modifier.fill_max_width().height(Dp(56.0)));
                SmoothScaling(p.get(), Modifier.weight(1.0), move || {
                    Column(
                        content = move || {
                            Box(modifier = Modifier.size_wh(Dp(300.0), Dp(100.0)));
                            AdaptiveRow(
                                content = move || {
                                    for _ in 0..4 {
                                        Box(modifier = Modifier.size_wh(Dp(120.0), Dp(40.0)));
                                    }
                                },
                            );
                            // (a lazy list needs nothing down the way it scrolls)
                            LazyColumn(
                                modifier = Modifier.height(Dp(200.0)),
                                content = |this: &mut LazyListScope| {
                                    this.items_list((0..100).collect::<Vec<i32>>(), |_: &i32| {
                                        Box(modifier = Modifier.size_wh(Dp(50.0), Dp(50.0)));
                                    });
                                },
                            );
                        },
                    );
                });
            },
        );
    }));
    rule.wait_for_idle();
    // Its widest (300); its height at the width it has (800): 100, the row on one line (40), the list 200; the bar
    // on top.
    assert_eq!(sizes.largest(), Some(IntSize::new(300, 100 + 40 + 200 + 56)));
    // As narrow as that: the row wraps two a line (40 + 8 + 40), the height it needs grows with it.
    resize(&rule, 300, 600);
    assert_eq!(sizes.largest(), Some(IntSize::new(300, 100 + 88 + 200 + 56)));
    resize(&rule, 800, 600);
    // The app's own.
    policy.set(SmoothScalingPolicy {
        window_min_size: WindowMinSize::Fixed(DpSize::new(Dp(400.0), Dp(300.0))),
        ..SmoothScalingDefaults::standard()
    });
    rule.wait_for_idle();
    assert_eq!(sizes.largest(), Some(IntSize::new(400, 300)));
    // None of KompozR's, and gone with it.
    policy.set(SmoothScalingPolicy { window_min_size: WindowMinSize::Unset, ..SmoothScalingDefaults::standard() });
    rule.wait_for_idle();
    assert_eq!(sizes.largest(), None);
    policy.set(SmoothScalingDefaults::standard());
    rule.wait_for_idle();
    assert!(sizes.largest().is_some());
    shown.set(false);
    rule.wait_for_idle();
    assert_eq!(sizes.largest(), None, "a SmoothScaling that leaves takes its request back");
}

fn content_scrolls_where_the_window_is_smaller_still() {
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            SmoothScaling(SmoothScalingDefaults::standard(), Modifier.test_tag("scaling"), move || {
                Row(content = move || {
                    Box(modifier = Modifier.size_wh(Dp(150.0), Dp(300.0)).test_tag("left"));
                    Box(modifier = Modifier.size_wh(Dp(150.0), Dp(300.0)).test_tag("right"));
                });
            });
        }),
        IntSize::new(200, 200),
    );
    // Laid out at what it needs (300 × 300), cut by the window, nothing squeezed.
    assert_eq!(bounds(&rule, "right").width(), 150.0);
    assert_eq!(bounds(&rule, "right").left, 150.0);
    assert_eq!(bounds(&rule, "scaling").width(), 200.0);
    rule.on_node_with_tag("scaling").perform_touch_input(|t| t.swipe_left());
    settle(&rule);
    assert_eq!(bounds(&rule, "right").right, 200.0, "scrolled to its end");
    rule.on_node_with_tag("scaling").perform_touch_input(|t| t.swipe_up());
    settle(&rule);
    assert_eq!(bounds(&rule, "right").bottom, 200.0);
    // Big enough: no scrolling, back at the start.
    resize(&rule, 800, 600);
    settle(&rule);
    assert_eq!((bounds(&rule, "left").left, bounds(&rule, "left").top), (0.0, 0.0));
}

fn readable_width_holds_a_line_of_characters() {
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            SmoothScaling(SmoothScalingDefaults::standard(), Modifier, move || {
                Column(
                    content = move || {
                        Box(modifier = Modifier.readable_width().fill_max_width().height(Dp(10.0)).test_tag("75"));
                        Box(modifier = Modifier
                            .readable_width(max_characters = 10)
                            .fill_max_width()
                            .height(Dp(10.0))
                            .test_tag("10"));
                    },
                );
            });
        }),
        IntSize::new(1280, 600),
    );
    let (w75, w10) = (bounds(&rule, "75").width(), bounds(&rule, "10").width());
    assert!(w10 > 30.0 && w10 < 200.0, "ten characters: {w10}");
    assert!((w75 / w10 - 7.5).abs() < 0.2, "75 of the same: {w75} vs {w10}");
    // Narrower than that: the window's.
    resize(&rule, 320, 600);
    assert_eq!(bounds(&rule, "75").width(), 320.0);
}

fn targets_follow_the_pointer_in_use() {
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            SmoothScaling(SmoothScalingDefaults::standard(), Modifier.fill_max_size().test_tag("scaling"), move || {
                Column(
                    content = move || {
                        Box(modifier = Modifier.test_tag("auto").minimum_target_size().size(Dp(10.0)));
                        Box(modifier = Modifier.test_tag("fixed").minimum_target_size(size = Dp(32.0)).size(Dp(10.0)));
                    },
                );
            });
        }),
        IntSize::new(600, 600),
    );
    let auto = |rule: &KompozTestRule| bounds(rule, "auto").width();
    // Before any pointer: a mouse's on the desktop.
    assert_eq!(auto(&rule), 24.0);
    assert_eq!(bounds(&rule, "fixed").width(), 32.0);
    rule.on_node_with_tag("scaling").perform_touch_input(|t| t.click());
    rule.wait_for_idle();
    assert_eq!(auto(&rule), 48.0, "a finger's");
    rule.on_node_with_tag("scaling").perform_mouse_input(|m| m.move_to(Offset::new(300.0, 300.0)));
    rule.wait_for_idle();
    assert_eq!(auto(&rule), 24.0, "a mouse's again");
    // A profile that says: the phone's always a finger's.
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        SmoothScaling(SmoothScalingDefaults::phone(), Modifier, move || {
            Box(modifier = Modifier.test_tag("auto").minimum_target_size().size(Dp(10.0)));
        });
    }));
    assert_eq!(auto(&rule), 48.0);
}
