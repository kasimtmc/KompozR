//! The window's least size a `SmoothScaling` finds by itself (stage 19, WP-N2): labels on one line and paragraphs
//! wrapping, a scroller's content shown whole, a floating button not over it, what scrolls by nature asking nothing,
//! the navigation's narrowest form; and the navigation's change of form, gliding or (animations off) at once.

#![allow(non_snake_case, non_upper_case_globals)]

#[path = "../../../core/kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_coroutines::{LocalEffectCoroutineContext, current_effect_coroutine_context};
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_material3::prelude::*;
use kompoz_material3_adaptive_navigation_suite::prelude::*;
use kompoz_runtime::*;
use kompoz_scaling::prelude::*;
use kompoz_test::KompozTestRule;
use kompoz_ui::platform::PlatformCallbacks;
use kompoz_ui::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

tests!(
    labels_stay_on_one_line_paragraphs_wrap,
    a_scroller_shows_its_content_whole,
    the_floating_button_doesnt_cover_the_content,
    what_scrolls_by_nature_asks_nothing,
    what_fits_any_width_needs_none,
    the_navigation_takes_the_form_that_fits,
    the_least_size_is_the_bars_whatever_the_form,
    a_change_of_form_glides,
    a_change_of_form_is_instant_without_animations,
    the_window_keeps_its_bars_as_the_content_scrolls,
    the_navigation_keeps_its_form_as_a_list_scrolls,
    what_scrolls_sideways_needs_no_width,
    a_long_line_in_a_weighted_share_is_a_paragraph,
    weighted_shares_wrap_a_sole_weighted_label_stays_whole,
);

/// The platform's side: what each owner asks of the window (px), on a screen of 1920 × 1080.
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
    fn screen_size(&self) -> Option<IntSize> {
        Some(IntSize::new(1920, 1080))
    }
}

impl MinSizes {
    fn least(&self) -> IntSize {
        *self.0.borrow().values().next().expect("a least size")
    }
}

/// A rule of `width` × `height` recording the least sizes asked for, `content` set.
fn rule_with(width: i32, height: i32, content: impl Content + 'static) -> (KompozTestRule, Rc<MinSizes>) {
    let rule = KompozTestRule::empty_with_viewport(IntSize::new(width, height));
    let sizes = Rc::new(MinSizes::default());
    rule.host().set_callbacks(Rc::new(Recorder(sizes.clone())));
    rule.set_content(content);
    rule.wait_for_idle();
    (rule, sizes)
}

fn bounds(rule: &KompozTestRule, tag: &str) -> Rect {
    rule.on_node_with_tag(tag).get_unclipped_bounds_in_root()
}

fn resize(rule: &KompozTestRule, width: i32, height: i32) {
    rule.host().set_viewport_size(IntSize::new(width, height));
    rule.wait_for_idle();
}

/// A box that draws (what the walk counts as content), `w` × `h` dp.
#[kompozable]
fn Drawn(w: f32, h: f32, tag: &'static str) {
    Box(modifier = Modifier.size_wh(Dp(w), Dp(h)).background(Color::Red).test_tag(tag));
}

const LABEL: &str = "Twelve words of a label that should never wrap here";
const PARAGRAPH: &str = "A paragraph is longer than a line should be: it runs on and on, past the seventy-five \
                         characters a policy lets a line of text run to, so it may wrap between its words wherever \
                         the window is narrower than its single line would be.";

fn labels_stay_on_one_line_paragraphs_wrap() {
    let (rule, sizes) = rule_with(
        1600,
        800,
        kompozable_lambda!(move || {
            SmoothScaling(SmoothScalingDefaults::standard(), Modifier, move || {
                Column(
                    content = move || {
                        Text(LABEL, modifier = Modifier.test_tag("label"));
                        Text(PARAGRAPH, modifier = Modifier.test_tag("paragraph"));
                    },
                );
            });
        }),
    );
    // On one line each at 1600: the label's line is the least width (the paragraph wraps under it).
    let label = bounds(&rule, "label").width();
    let paragraph = bounds(&rule, "paragraph").width();
    assert!(paragraph > label * 1.5, "{label} {paragraph}");
    let least = sizes.least();
    assert!((least.width as f32 - label).abs() <= 1.0, "{least:?} vs a label {label} wide");
    // There, the label still on one line, the paragraph on several.
    let height = bounds(&rule, "label").height();
    resize(&rule, least.width, 800);
    assert_eq!(bounds(&rule, "label").height(), height);
    assert!(bounds(&rule, "paragraph").height() > height * 2.0);
}

fn a_scroller_shows_its_content_whole() {
    let (rule, sizes) = rule_with(
        800,
        300,
        kompozable_lambda!(move || {
            SmoothScaling(SmoothScalingDefaults::standard(), Modifier, move || {
                Column(
                    modifier = Modifier.fill_max_size().vertical_scroll(&remember_scroll_state()).padding(Dp(16.0)),
                    content = move || {
                        Drawn(300.0, 200.0, "a");
                        Drawn(300.0, 200.0, "b");
                        // (room at the end, as for a button over it: not content to show)
                        Spacer(modifier = Modifier.height(Dp(96.0)));
                    },
                );
            });
        }),
    );
    // Its top padding and the two boxes: the trailing room (the spacer, the bottom padding) isn't asked for.
    assert_eq!(sizes.least().height, 16 + 200 + 200);
    // Scrolled, the same: the content as if at its start.
    rule.on_node_with_tag("b").perform_scroll_to();
    rule.wait_for_idle();
    assert_eq!(sizes.least().height, 16 + 200 + 200);
}

fn the_floating_button_doesnt_cover_the_content() {
    let (rule, sizes) = rule_with(
        800,
        400,
        kompozable_lambda!(move || {
            SmoothScaling(SmoothScalingDefaults::standard(), Modifier, move || {
                Scaffold(
                    floating_action_button = {
                        Box(modifier = Modifier.size(Dp(56.0)).background(Color::Blue).test_tag("fab"));
                    },
                    content = |padding: PaddingValues| {
                        Column(
                            modifier = Modifier
                                .fill_max_size()
                                .vertical_scroll(&remember_scroll_state())
                                .padding_values(padding),
                            content = move || {
                                Box(modifier = Modifier.fill_max_width().height(Dp(200.0)).background(Color::Red));
                                Box(modifier = Modifier.fill_max_width().height(Dp(100.0)).background(Color::Red));
                            },
                        );
                    },
                );
            });
        }),
    );
    let fab = bounds(&rule, "fab");
    // The content (300) above the button: the button's height and its margin under it (16 dp).
    let room_under_fab = 400.0 - fab.bottom;
    let expected = 300.0 + fab.height() + room_under_fab;
    assert!((sizes.least().height as f32 - expected).abs() <= 1.0, "{:?} vs {expected}", sizes.least());
}

fn what_scrolls_by_nature_asks_nothing() {
    // A column taller than the screen (90% of 1080 at most): it scrolls, as a lazy list does.
    let (_rule, sizes) = rule_with(
        800,
        400,
        kompozable_lambda!(move || {
            SmoothScaling(SmoothScalingDefaults::standard(), Modifier, move || {
                Column(
                    content = move || {
                        Column(
                            modifier = Modifier.height(Dp(200.0)).vertical_scroll(&remember_scroll_state()),
                            content = move || {
                                for _ in 0..30 {
                                    Drawn(100.0, 100.0, "row");
                                }
                            },
                        );
                        LazyColumn(
                            modifier = Modifier.height(Dp(100.0)),
                            content = |this: &mut LazyListScope| {
                                this.items_list((0..100).collect::<Vec<i32>>(), |_: &i32| {
                                    Drawn(50.0, 50.0, "item");
                                });
                            },
                        );
                    },
                );
            });
        }),
    );
    assert_eq!(sizes.least().height, 200 + 100);
}

/// What fits any width it is given needs none of it: a flow row's items wrap (a column asks each child's width with
/// all the height it wants), a picture scales, a text field scrolls its text, a required size overflows its parent
/// (one following the window would else grow the window): the least width is the widest of what can't shrink.
fn what_fits_any_width_needs_none() {
    let photo = ImageBitmap::from_pixels(640, 4, vec![255; 640 * 4 * 4]).unwrap();
    let (_rule, sizes) = rule_with(
        1600,
        800,
        kompozable_lambda!(move || {
            let photo = photo.clone();
            SmoothScaling(SmoothScalingDefaults::standard(), Modifier, move || {
                let photo = photo.clone();
                Column(
                    content = move || {
                        Drawn(200.0, 20.0, "widest");
                        FlowRow(
                            content = || {
                                for _ in 0..6 {
                                    Drawn(150.0, 20.0, "chip");
                                }
                            },
                        );
                        BitmapImage(photo.clone(), None);
                        BasicTextField(TextFieldState::new(&"a".repeat(300)));
                        Box(modifier = Modifier.required_width(Dp(900.0)), content = || Drawn(100.0, 20.0, "inside"));
                    },
                );
            });
        }),
    );
    assert_eq!(sizes.least().width, 200);
}

/// A shell: a navigation suite of three items whose type `smooth_navigation_suite_type` picks (`seen`), and a
/// screen `screen` dp wide at least, `animations` off with a motion scale of 0.
#[kompozable]
fn Shell(screen: f32, seen: Rc<RefCell<Vec<NavigationSuiteType>>>, animations: bool) {
    SmoothScaling(SmoothScalingDefaults::standard(), Modifier, move || {
        let kind = smooth_navigation_suite_type();
        seen.borrow_mut().push(kind);
        let shell = move || {
            NavigationSuiteScaffold(
                navigation_suite_type = kind,
                navigation_items = move || {
                    for (i, label) in ["One", "Two", "Three"].into_iter().enumerate() {
                        NavigationSuiteItem(
                            selected = i == 0,
                            on_click = || {},
                            icon = || Box(modifier = Modifier.size(Dp(24.0))),
                            label = Some(Rc::new(move || Text(label)) as Rc<dyn Fn()>),
                            navigation_suite_type = kind,
                        );
                    }
                },
                content = move || {
                    Column(
                        modifier =
                            Modifier.fill_max_size().vertical_scroll(&remember_scroll_state()).test_tag("screen"),
                        content = move || {
                            Drawn(screen, 300.0, "content");
                        },
                    );
                },
            );
        };
        if animations {
            shell();
        } else {
            let context = current_effect_coroutine_context().plus_element(MotionDurationScale::new(0.0));
            KompozitionLocalProvider(&[LocalEffectCoroutineContext.provides_unequal(context)], shell);
        }
    });
}

fn the_navigation_takes_the_form_that_fits() {
    let seen: Rc<RefCell<Vec<NavigationSuiteType>>> = Rc::default();
    let s = seen.clone();
    let (rule, _) = rule_with(400, 800, kompozable_lambda!(move || Shell(300.0, s.clone(), true)));
    let last = || *seen.borrow().last().expect("composed");
    assert_eq!(last(), NavigationSuiteType::ShortNavigationBarCompact);
    // Medium: a collapsed rail (the screen, 300, fits beside 96).
    resize(&rule, 700, 800);
    assert_eq!(last(), NavigationSuiteType::WideNavigationRailCollapsed);
    // Expanded: the expanded rail.
    resize(&rule, 1000, 800);
    assert_eq!(last(), NavigationSuiteType::WideNavigationRailExpanded);
    // Short: the bar with its labels beside the icons.
    resize(&rule, 1000, 400);
    assert_eq!(last(), NavigationSuiteType::ShortNavigationBarMedium);
    // Composed again only as the type changes, not at each size.
    resize(&rule, 1000, 800);
    let count = seen.borrow().len();
    resize(&rule, 1010, 800);
    resize(&rule, 1020, 800);
    assert_eq!(seen.borrow().len(), count);

    // A screen too wide for a rail beside it: the bar, on a medium window too.
    let seen: Rc<RefCell<Vec<NavigationSuiteType>>> = Rc::default();
    let s = seen.clone();
    let (rule, _) = rule_with(700, 800, kompozable_lambda!(move || Shell(650.0, s.clone(), true)));
    let last = || *seen.borrow().last().expect("composed");
    assert_eq!(last(), NavigationSuiteType::ShortNavigationBarMedium);
    // Wide enough for the collapsed rail, not the expanded one (650 + 220 > 860).
    resize(&rule, 860, 800);
    assert_eq!(last(), NavigationSuiteType::WideNavigationRailCollapsed);
    // Back under it: the rail stays within the margin (24 dp), then the bar.
    resize(&rule, 740, 800);
    assert_eq!(last(), NavigationSuiteType::WideNavigationRailCollapsed);
    resize(&rule, 700, 800);
    assert_eq!(last(), NavigationSuiteType::ShortNavigationBarMedium);
}

fn the_least_size_is_the_bars_whatever_the_form() {
    let seen: Rc<RefCell<Vec<NavigationSuiteType>>> = Rc::default();
    let s = seen.clone();
    let (rule, sizes) = rule_with(1000, 800, kompozable_lambda!(move || Shell(300.0, s.clone(), false)));
    assert!(seen.borrow().last().is_some_and(|t| *t == NavigationSuiteType::WideNavigationRailExpanded));
    let wide = sizes.least();
    resize(&rule, 400, 800);
    assert_eq!(*seen.borrow().last().unwrap(), NavigationSuiteType::ShortNavigationBarCompact);
    let narrow = sizes.least();
    assert_eq!(wide, narrow);
    // The screen's width, its content's height above a bar.
    assert_eq!(narrow.width, 300);
    let bar = 800.0 - bounds(&rule, "screen").bottom;
    assert!((narrow.height as f32 - (300.0 + bar)).abs() <= 1.0, "{narrow:?}, a bar {bar} tall");
}

fn a_change_of_form_glides() {
    let seen: Rc<RefCell<Vec<NavigationSuiteType>>> = Rc::default();
    let s = seen.clone();
    let (rule, _) = rule_with(400, 800, kompozable_lambda!(move || Shell(300.0, s.clone(), true)));
    assert_eq!(bounds(&rule, "screen").left, 0.0);
    rule.main_clock().set_auto_advance(false);
    rule.host().set_viewport_size(IntSize::new(700, 800));
    rule.main_clock().advance_time_by_frame();
    rule.main_clock().advance_time_by_frame();
    rule.main_clock().advance_time_by(48);
    // On its way: the screen's start between the bar's (0) and the rail's (96), the screen below the bar's top.
    let left = bounds(&rule, "screen").left;
    assert!(left > 0.0 && left < 96.0, "mid-way: {left}");
    rule.main_clock().advance_time_by(1000);
    assert_eq!(bounds(&rule, "screen").left, 96.0);
    assert_eq!(bounds(&rule, "screen").bottom, 800.0);
}

fn a_change_of_form_is_instant_without_animations() {
    let seen: Rc<RefCell<Vec<NavigationSuiteType>>> = Rc::default();
    let s = seen.clone();
    let (rule, _) = rule_with(400, 800, kompozable_lambda!(move || Shell(300.0, s.clone(), false)));
    rule.main_clock().set_auto_advance(false);
    rule.host().set_viewport_size(IntSize::new(700, 800));
    rule.main_clock().advance_time_by_frame();
    rule.main_clock().advance_time_by_frame();
    rule.main_clock().advance_time_by_frame();
    assert_eq!(bounds(&rule, "screen").left, 96.0);
}

/// A screen wider than a phone (the window under its least size, which a phone can't be made larger than): the
/// content scrolls sideways under the window's bars, which stay in it — the navigation bar no wider than the window,
/// its four items on the screen, the scaffold's top bar and button too, wherever the content is scrolled to.
fn the_window_keeps_its_bars_as_the_content_scrolls() {
    let (rule, _) = rule_with(
        320,
        700,
        kompozable_lambda!(move || {
            SmoothScaling(SmoothScalingDefaults::standard(), Modifier, move || {
                let kind = NavigationSuiteType::ShortNavigationBarCompact;
                NavigationSuiteScaffold(
                    navigation_suite_type = kind,
                    navigation_items = move || {
                        for (i, label) in ["One", "Two", "Three", "Four"].into_iter().enumerate() {
                            NavigationSuiteItem(
                                selected = i == 3,
                                on_click = || {},
                                icon = || Box(modifier = Modifier.size(Dp(24.0))),
                                label =
                                    Some(Rc::new(move || Text(label, modifier = Modifier.test_tag(label)))
                                        as Rc<dyn Fn()>),
                                navigation_suite_type = kind,
                            );
                        }
                    },
                    content = move || {
                        Scaffold(
                            top_bar = || {
                                Box(modifier = Modifier.fill_max_width().height(Dp(56.0)).test_tag("top"));
                            },
                            floating_action_button = || Drawn(56.0, 56.0, "button"),
                            content = |_| Drawn(500.0, 300.0, "content"),
                        );
                    },
                );
            });
        }),
    );
    let on_screen = |rule: &KompozTestRule| {
        let top = bounds(rule, "top");
        assert_eq!((top.left, top.width()), (0.0, 320.0), "the top bar: {top:?}");
        let button = bounds(rule, "button");
        assert!(button.left >= 0.0 && button.right <= 320.0, "the button: {button:?}");
        for label in ["One", "Two", "Three", "Four"] {
            // (an item's label, merged into the item's node)
            let item =
                named_args!(rule.on_node_with_tag(label, use_unmerged_tree = true)).get_unclipped_bounds_in_root();
            assert!(item.left >= 0.0 && item.right <= 320.0 && item.bottom <= 700.0, "{label}: {item:?}");
        }
    };
    // Laid out at what it needs (500 wide), the window showing its start.
    assert_eq!(bounds(&rule, "content").width(), 500.0);
    on_screen(&rule);
    // Scrolled sideways to its end: the content under the bars moved, the bars where they were.
    let before = bounds(&rule, "content").left;
    rule.on_node_with_tag("content").perform_touch_input(|t| t.swipe_left_with(300.0, 20.0, 300));
    rule.wait_for_idle();
    let after = bounds(&rule, "content").left;
    assert!(after < before - 100.0, "the content scrolled: {before} → {after}");
    on_screen(&rule);
}

/// A navigation shell over a lazy list whose every 20th item is too wide for a rail beside it (700 of a window of
/// about 760), the others narrow (400) — or, while `pip`, a small video only (an app showing just its video in a
/// picture-in-picture window).
#[kompozable]
fn ListShell(
    pip: MutableState<bool>,
    list: Rc<RefCell<Option<LazyListState>>>,
    seen: Rc<RefCell<Vec<NavigationSuiteType>>>,
) {
    if pip.get() {
        Drawn(100.0, 50.0, "video");
        return;
    }
    SmoothScaling(SmoothScalingDefaults::standard(), Modifier, move || {
        let kind = smooth_navigation_suite_type();
        seen.borrow_mut().push(kind);
        let state = remember_lazy_list_state();
        *list.borrow_mut() = Some(state.clone());
        NavigationSuiteScaffold(
            navigation_suite_type = kind,
            navigation_items = move || {
                for (i, label) in ["One", "Two", "Three"].into_iter().enumerate() {
                    NavigationSuiteItem(
                        selected = i == 0,
                        on_click = || {},
                        icon = || Box(modifier = Modifier.size(Dp(24.0))),
                        label = Some(Rc::new(move || Text(label)) as Rc<dyn Fn()>),
                        navigation_suite_type = kind,
                    );
                }
            },
            content = move || {
                LazyColumn(
                    modifier = Modifier.fill_max_size(),
                    state = state.clone(),
                    content = |this: &mut LazyListScope| {
                        this.items(200, |i| Drawn(if i % 20 == 0 { 700.0 } else { 400.0 }, 80.0, "item"));
                    },
                );
            },
        );
    });
}

/// The user's Windows finding: after the window had been in picture-in-picture and back, scrolling the components
/// screen turned its navigation from a bar to a rail and back. What the screen needs was asked again as it scrolled
/// (its content changed), and a lazy list answered with the items in view: narrow ones only, the rail fitting; a
/// wide one again, the bar. (Before picture-in-picture the window had grown since its needs were first asked, and
/// those stood.) A lazy list's need is the widest of the items it has had: the same wherever it is scrolled.
fn the_navigation_keeps_its_form_as_a_list_scrolls() {
    let seen: Rc<RefCell<Vec<NavigationSuiteType>>> = Rc::default();
    let list: Rc<RefCell<Option<LazyListState>>> = Rc::default();
    let pip = mutable_state_of(false);
    let (s, l, p) = (seen.clone(), list.clone(), pip.clone());
    let (rule, _) = rule_with(760, 800, kompozable_lambda!(move || ListShell(p.clone(), l.clone(), s.clone())));
    let last = || *seen.borrow().last().expect("composed");
    // Its first items show a wide one: the bar.
    assert_eq!(last(), NavigationSuiteType::ShortNavigationBarMedium);
    // Scrolled through it (past narrow items only, and wide ones again), its needs asked again at each step (the
    // window a pixel narrower each time: wherever the rail would fit beside 400, nowhere beside 700): the items in
    // view are no change of what the screen needs, the bar stays.
    let scroll_through = |rule: &KompozTestRule| {
        for (step, index) in (0..120).step_by(5).enumerate() {
            let state = list.borrow().clone().expect("composed");
            state.request_scroll_to_item(index);
            rule.wait_for_idle();
            assert_eq!(state.first_visible_item_index(), index);
            resize(rule, 760 - 1 - step as i32, 800);
            assert_eq!(last(), NavigationSuiteType::ShortNavigationBarMedium, "scrolled to {index}");
        }
        resize(rule, 760, 800);
    };
    scroll_through(&rule);
    // Shown in a picture-in-picture window (only its video, the window small) and back: the same as it scrolls.
    pip.set(true);
    resize(&rule, 480, 270);
    pip.set(false);
    resize(&rule, 760, 800);
    assert_eq!(last(), NavigationSuiteType::ShortNavigationBarMedium);
    scroll_through(&rule);
}

/// What scrolls sideways needs none of its content's width (stage 19): a lazy row of wide items (twenty of 200 dp,
/// as the showcase's snapping row), a row that scrolls in a column as wide as its content (`width(IntrinsicSize.Max)`)
/// — before it is scrolled and after, its items scrolled away counting no more than those in view. Across its axis
/// (its height) it still needs its items'.
fn what_scrolls_sideways_needs_no_width() {
    let list: Rc<RefCell<Option<LazyListState>>> = Rc::default();
    let l = list.clone();
    let (rule, sizes) = rule_with(
        760,
        800,
        kompozable_lambda!(move || {
            let l = l.clone();
            SmoothScaling(SmoothScalingDefaults::standard(), Modifier, move || {
                let state = remember_lazy_list_state();
                *l.borrow_mut() = Some(state.clone());
                Column(
                    content = move || {
                        Drawn(300.0, 40.0, "widest");
                        LazyRow(
                            modifier = Modifier.fill_max_width().height(Dp(120.0)),
                            state = state.clone(),
                            horizontal_arrangement = Arrangement::spaced_by(Dp(12.0)),
                            content = |this: &mut LazyListScope| {
                                this.items(20, |_| Drawn(200.0, 120.0, "card"));
                            },
                        );
                        Column(
                            modifier = Modifier.width_intrinsic(IntrinsicSize::Max),
                            content = || {
                                Row(
                                    modifier = Modifier.horizontal_scroll(&remember_scroll_state()),
                                    content = || {
                                        for _ in 0..6 {
                                            Drawn(200.0, 50.0, "chip");
                                        }
                                    },
                                );
                            },
                        );
                    },
                );
            });
        }),
    );
    assert_eq!(sizes.least(), IntSize::new(300, 40 + 120 + 50));
    // Scrolled through (its needs asked again at each step, the window a pixel narrower each time): the same.
    for (step, index) in (0..20).step_by(4).enumerate() {
        let state = list.borrow().clone().expect("composed");
        state.request_scroll_to_item(index);
        rule.wait_for_idle();
        resize(&rule, 760 - 1 - step as i32, 800);
        assert_eq!(sizes.least().width, 300, "scrolled to {index}");
    }
    let state = list.borrow().clone().expect("composed");
    assert!(state.first_visible_item_index() >= 12, "scrolled: {}", state.first_visible_item_index());
}

/// A text longer than a readable line (in characters) is a paragraph, however narrow its letters (a proportional
/// font's are narrower than its "0": the showcase's 92-character line in Noto Sans is under 75 "0" wide): kept whole
/// in a row's weighted half, it asked for twice its line — the showcase's components screen asked for a window
/// 1213 dp wide. A label of a readable line stays whole.
fn a_long_line_in_a_weighted_share_is_a_paragraph() {
    // (the fake fonts' letters are all as wide as their "0": these are half as wide as the style's)
    let narrow = |text: String| {
        kompoz_text::build_annotated_string(move |b| {
            b.with_style(kompoz_text::SpanStyle { font_size: 7.sp(), ..kompoz_text::SpanStyle::Default }, |b| {
                b.append(&text)
            })
        })
    };
    let long = narrow("word ".repeat(18)); // (90 characters, 45 "0" wide)
    let short = narrow("word ".repeat(14).trim_end().to_string()); // (69 characters)
    let (_rule, sizes) = rule_with(
        1600,
        800,
        kompozable_lambda!(move || {
            let (long, short) = (long.clone(), short.clone());
            SmoothScaling(SmoothScalingDefaults::standard(), Modifier, move || {
                let (long, short) = (long.clone(), short.clone());
                Column(
                    content = move || {
                        let long = long.clone();
                        Row(
                            modifier = Modifier.fill_max_width(),
                            content = move || {
                                Text("Short", modifier = Modifier.weight(1.0), font_size = 14.sp());
                                Text(long.clone(), modifier = Modifier.weight(1.0), font_size = 14.sp());
                            },
                        );
                        Text(short.clone(), font_size = 14.sp());
                    },
                );
            });
        }),
    );
    // The label's line (69 letters of 3.5 px), not twice the paragraph's (90 of them).
    let least = sizes.least();
    assert!((least.width - 242).abs() <= 1, "{least:?}");
}

/// Texts in weighted shares of a row wrap in their shares (stage 19): the room is the row's, divided by the weights —
/// two halves holding a label each don't ask for twice the longer line (the showcase's text section asked for a
/// window 1042 dp wide). A sole weighted text (a title between an icon and a switch) takes all the room left: its
/// label stays whole.
fn weighted_shares_wrap_a_sole_weighted_label_stays_whole() {
    const HALF: &str = "Forty characters of a half that may wrap"; // (40 × 7 px)
    let (_rule, sizes) = rule_with(
        1600,
        800,
        kompozable_lambda!(move || {
            SmoothScaling(SmoothScalingDefaults::standard(), Modifier, move || {
                Column(
                    content = move || {
                        Row(
                            modifier = Modifier.fill_max_width(),
                            content = || {
                                Text(HALF, modifier = Modifier.weight(1.0), font_size = 14.sp());
                                Text(HALF, modifier = Modifier.weight(1.0), font_size = 14.sp());
                            },
                        );
                        Row(
                            modifier = Modifier.fill_max_width(),
                            content = || {
                                Drawn(24.0, 24.0, "icon");
                                Text(LABEL, modifier = Modifier.weight(1.0), font_size = 14.sp());
                                Drawn(24.0, 24.0, "switch");
                            },
                        );
                    },
                );
            });
        }),
    );
    // The sole weighted label's line (51 × 7 px) and the two boxes beside it; not the halves' 2 × 280.
    assert_eq!(sizes.least().width, 51 * 7 + 48);
}
