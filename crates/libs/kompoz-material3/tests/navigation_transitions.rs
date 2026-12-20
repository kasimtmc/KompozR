//! Material 3's navigation transitions as Compose's material3 (1.6.0-alpha01) has them (NavigationTransitions.kt,
//! new in 1.6): the horizontal shared axis forward and backward transforms (a fifth of the width, the cross-fade
//! after 50 ms, the backward one's content coming back behind), its predictive back transform (the leaving content
//! scaled about 90% across — the middle from the right edge —, following the touch's vertical movement damped, the
//! one coming back 5% smaller still, a fifth to the start, under the scrim), the scrim's color in light and dark
//! themes, the fade through transform and its predictive back, and 1.6's TransitionSamples.kt (2). Density 1: dp
//! are px; the viewport is 400 × 800.

#![allow(non_snake_case, non_upper_case_globals)]

#[path = "../../../core/kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_animation::*;
use kompoz_coroutines::LaunchedEffect;
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_material3::prelude::*;
use kompoz_material3::{FadeThroughNavigationTransitions, HorizontalSharedAxisNavigationTransitions};
use kompoz_navigationevent::NavigationEvent;
use kompoz_runtime::*;
use kompoz_test::KompozTestRule;
use kompoz_ui::platform::LocalDensity;
use kompoz_ui::{Alignment, Modifier};

tests!(
    shared_axis_forward_slides_both_a_fifth_towards_the_start,
    shared_axis_backward_slides_towards_the_end_the_one_coming_back_behind,
    shared_axis_predictive_back_scales_and_moves_both_contents,
    shared_axis_scrim_is_lighter_in_a_light_theme,
    fade_through_fades_the_new_one_in_after_the_old_one_from_80_percent,
    fade_through_predictive_back_scales_the_leaving_content_about_its_center,
    // 1.6's TransitionSamples.kt
    horizontal_shared_axis_transition_sample,
    fade_through_transition_sample,
);

fn near(a: f32, b: f32, by: f32) -> bool {
    (a - b).abs() <= by
}

fn bounds(rule: &KompozTestRule, tag: &str) -> Rect {
    rule.on_node_with_tag(tag).get_unclipped_bounds_in_root()
}

fn exists(rule: &KompozTestRule, tag: &str) -> bool {
    !rule.on_all_nodes_with_tag(tag).fetch_semantics_nodes().is_empty()
}

/// A content of the whole window, tagged by its number, red the first, blue the others.
#[kompozable]
fn Page(n: i32) {
    let color = if n == 1 { Color::Red } else { Color::Blue };
    Box(
        modifier = Modifier.fill_max_size().background(color).test_tag(format!("sayfa {n}")),
        content = move || Text(format!("n={n}")),
    );
}

/// An AnimatedContent from page 1 to `target` (forward when it grows), by the shared axis transforms.
fn shared_axis_rule(target: MutableState<i32>) -> KompozTestRule {
    KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            AnimatedContent(
                target.get(),
                transition_spec = |scope: &AnimatedContentTransitionScope<i32>| {
                    if scope.target_state() > scope.initial_state() {
                        HorizontalSharedAxisNavigationTransitions.forward_transform()
                    } else {
                        HorizontalSharedAxisNavigationTransitions.backward_transform()
                    }
                },
                content = |_: &AnimatedContentScope, n: i32| Page(n),
            );
        }),
        IntSize::new(400, 800),
    )
}

fn shared_axis_forward_slides_both_a_fifth_towards_the_start() {
    let forward = HorizontalSharedAxisNavigationTransitions.forward_transform();
    assert_eq!(forward.target_content_z_index(), 0.0);
    let target = mutable_state_of(1);
    let rule = shared_axis_rule(target.clone());
    rule.main_clock().set_auto_advance(false);
    target.set(2);
    rule.advance_frame();
    rule.advance_frame();
    // At its start: the new page a fifth of the width (80) to the end, still transparent (the fade waits 50 ms),
    // the old one in place, opaque.
    assert!(near(bounds(&rule, "sayfa 2").left, 80.0, 0.5) && near(bounds(&rule, "sayfa 1").left, 0.0, 0.5));
    let canvas = rule.draw();
    assert!(canvas.rect_colors.contains(&Color::Red) && !canvas.rect_colors.contains(&Color::Blue));
    rule.advance_frame();
    rule.advance_frame();
    rule.advance_frame();
    // Under way: both moving towards the start, the new one fading in.
    let (new, old) = (bounds(&rule, "sayfa 2"), bounds(&rule, "sayfa 1"));
    assert!(new.left > 40.0 && new.left < 79.5, "{new:?}");
    assert!(old.left < -0.5 && old.left > -40.0, "{old:?}");
    rule.advance_time_by(48);
    // (past its delay: fading in)
    assert!(rule.draw().rect_colors.contains(&Color::Blue));
    rule.main_clock().set_auto_advance(true);
    rule.wait_for_idle();
    assert!(!exists(&rule, "sayfa 1") && near(bounds(&rule, "sayfa 2").left, 0.0, 0.5));
}

fn shared_axis_backward_slides_towards_the_end_the_one_coming_back_behind() {
    let backward = HorizontalSharedAxisNavigationTransitions.backward_transform();
    assert_eq!(backward.target_content_z_index(), -10.0);
    // (to page 2 first: a content is drawn at the z index of the spec it entered by — Compose's `remember {
    // transitionSpec() }` per content —, the first one's that of the spec of no change, here the backward one's)
    let target = mutable_state_of(1);
    let rule = shared_axis_rule(target.clone());
    target.set(2);
    rule.wait_for_idle();
    rule.main_clock().set_auto_advance(false);
    target.set(1);
    for _ in 0..5 {
        rule.advance_frame();
    }
    // The page coming back slides in from a fifth to the start; the one leaving goes towards the end.
    let (back, leaving) = (bounds(&rule, "sayfa 1"), bounds(&rule, "sayfa 2"));
    assert!(back.left < -40.0 && back.left > -79.5, "{back:?}");
    assert!(leaving.left > 0.5 && leaving.left < 40.0, "{leaving:?}");
    // (once past the fade's delay, the one coming back is drawn first: behind the one leaving)
    rule.advance_time_by(48);
    let texts = rule.draw().texts.clone();
    assert!(texts.contains(&"n=1".to_string()), "{texts:?}");
    assert_eq!(texts.iter().rfind(|t| t.starts_with("n=")).cloned(), Some("n=2".to_string()), "{texts:?}");
    rule.main_clock().set_auto_advance(true);
    rule.wait_for_idle();
    assert!(!exists(&rule, "sayfa 2") && near(bounds(&rule, "sayfa 1").left, 0.0, 0.5));
}

/// A deferred AnimatedContent from page 2 back to page 1 moved by `predictive` as the back gesture of `event` goes.
fn predictive_rule(
    state: DeferredTransitionState<i32>,
    event: MutableState<NavigationEvent>,
    fade_through: bool,
) -> KompozTestRule {
    KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let transition = remember_deferred_transition(state.clone());
            let scrim_color = HorizontalSharedAxisNavigationTransitions.scrim_color();
            let density = LocalDensity.current();
            let e = event.clone();
            transition.DeferredAnimatedContent(
                transition_spec = move |_: &AnimatedContentTransitionScope<i32>| {
                    if fade_through {
                        FadeThroughNavigationTransitions.transform()
                    } else {
                        HorizontalSharedAxisNavigationTransitions.backward_transform()
                    }
                },
                mutable_transform_spec = move |_: &AnimatedContentTransitionScope<i32>| {
                    let e = e.clone();
                    Some(if fade_through {
                        FadeThroughNavigationTransitions.predictive_back_transform(move || e.get(), density)
                    } else {
                        HorizontalSharedAxisNavigationTransitions.predictive_back_transform(
                            move || e.get(),
                            density,
                            scrim_color,
                        )
                    })
                },
                content = |_: &AnimatedContentScope, n: i32| Page(n),
            );
        }),
        IntSize::new(400, 800),
    )
}

fn event(progress: f32, touch_y: f32, swipe_edge: i32) -> NavigationEvent {
    NavigationEvent { swipe_edge, progress, touch_x: 0.0, touch_y, frame_time_millis: 0 }
}

/// The scale a predictive back's progress gives the leaving content (1 − 15% of its eased progress).
fn leaving_scale(progress: f32) -> f32 {
    1.0 - CubicBezierEasing::constant(0.1, 0.1, 0.0, 1.0).transform(progress) * 0.15
}

fn shared_axis_predictive_back_scales_and_moves_both_contents() {
    let state = DeferredTransitionState(2);
    let back = mutable_state_of(event(0.0, 400.0, NavigationEvent::EDGE_LEFT));
    let rule = predictive_rule(state.clone(), back.clone(), false);
    rule.wait_for_idle();
    state.defer(1);
    back.set(event(0.5, 400.0, NavigationEvent::EDGE_LEFT));
    rule.advance_frame();
    rule.advance_frame();
    assert!(exists(&rule, "sayfa 1"));
    let scale = leaving_scale(0.5);
    // The one leaving: scaled about 90% across (its right edge drawn in by (1 − scale) × 10% of the width), not moved
    // down (the touch hasn't moved).
    let leaving = bounds(&rule, "sayfa 2");
    assert!(near(leaving.width(), 400.0 * scale, 1.0), "{leaving:?} {scale}");
    assert!(near(leaving.left, 360.0 * (1.0 - scale), 1.0) && near(leaving.center().y, 400.0, 1.0), "{leaving:?}");
    // The one coming back: 5% smaller still, a fifth of the width (80) to the start, under the light scheme's scrim
    // at 20%.
    // (its offset added to the transition's own, the backward slide's start: another fifth to the start)
    let coming = bounds(&rule, "sayfa 1");
    assert!(near(coming.width(), 400.0 * (scale - 0.05), 1.0), "{coming:?}");
    assert!(near(coming.center().x, 200.0 - 80.0 - 80.0, 1.0), "{coming:?}");
    let scrim = named_args!(light_color_scheme().scrim.copy(alpha = 0.2));
    assert!(rule.draw().rect_colors.contains(&scrim), "the veil");
    // From the right edge: scaled about the middle. The touch moving up 200 of the 400 to half the height: the
    // content follows, damped, up to what the scaling freed (less 8 dp).
    back.set(event(0.5, 200.0, NavigationEvent::EDGE_RIGHT));
    rule.advance_frame();
    let moved = bounds(&rule, "sayfa 2");
    let freed = ((800.0 - 800.0 * scale) / 2.0 - 8.0).max(0.0);
    let ratio: f32 = 200.0 / 400.0;
    let dy = freed * (1.0 - (1.0 - ratio) * (1.0 - ratio));
    assert!(near(moved.center().x, 200.0, 1.0), "{moved:?}");
    assert!(near(moved.center().y, 400.0 - dy.trunc(), 1.0), "{moved:?} {dy}");
    // Let go: the transition takes over; page 1 alone, in place.
    state.animate_to(1);
    rule.wait_for_idle();
    assert!(!exists(&rule, "sayfa 2") && near(bounds(&rule, "sayfa 1").left, 0.0, 0.5));
}

fn shared_axis_scrim_is_lighter_in_a_light_theme() {
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let s = seen.clone();
    let _rule = KompozTestRule::new(kompozable_lambda!(move || {
        let (s1, s2) = (s.clone(), s.clone());
        MaterialTheme(
            color_scheme = light_color_scheme(),
            content = move || s1.borrow_mut().push(HorizontalSharedAxisNavigationTransitions.scrim_color()),
        );
        MaterialTheme(
            color_scheme = dark_color_scheme(),
            content = move || s2.borrow_mut().push(HorizontalSharedAxisNavigationTransitions.scrim_color()),
        );
    }));
    let seen = seen.borrow();
    assert_eq!(seen[0], named_args!(light_color_scheme().scrim.copy(alpha = 0.2)));
    assert_eq!(seen[1], named_args!(dark_color_scheme().scrim.copy(alpha = 0.8)));
}

fn fade_through_fades_the_new_one_in_after_the_old_one_from_80_percent() {
    let target = mutable_state_of(1);
    let t = target.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            AnimatedContent(
                t.get(),
                transition_spec =
                    |_: &AnimatedContentTransitionScope<i32>| FadeThroughNavigationTransitions.transform(),
                content = |_: &AnimatedContentScope, n: i32| Page(n),
            );
        }),
        IntSize::new(400, 800),
    );
    rule.main_clock().set_auto_advance(false);
    target.set(2);
    rule.advance_frame();
    rule.advance_frame();
    // At first the new one is at 80% and transparent (its fade waits for the old one's 90 ms), the old one opaque.
    let new = bounds(&rule, "sayfa 2");
    assert!(near(new.width(), 320.0, 0.5) && near(new.center().x, 200.0, 0.5), "{new:?}");
    let canvas = rule.draw();
    assert!(canvas.rect_colors.contains(&Color::Red) && !canvas.rect_colors.contains(&Color::Blue));
    rule.advance_frame();
    rule.advance_frame();
    // Then the new one grows, the old one towards 105%.
    assert!(bounds(&rule, "sayfa 2").width() > 320.5 && bounds(&rule, "sayfa 1").width() > 400.5);
    rule.advance_time_by(80);
    // (90 ms in: the old one nearly gone, the new one not yet fading in)
    let canvas = rule.draw();
    assert!(canvas.layer_alphas.iter().all(|a| *a < 0.2), "{:?}", canvas.layer_alphas);
    rule.main_clock().set_auto_advance(true);
    rule.wait_for_idle();
    assert!(!exists(&rule, "sayfa 1") && near(bounds(&rule, "sayfa 2").width(), 400.0, 0.5));
}

fn fade_through_predictive_back_scales_the_leaving_content_about_its_center() {
    let state = DeferredTransitionState(2);
    let back = mutable_state_of(event(0.0, 400.0, NavigationEvent::EDGE_LEFT));
    let rule = predictive_rule(state.clone(), back.clone(), true);
    rule.wait_for_idle();
    state.defer(1);
    back.set(event(0.8, 400.0, NavigationEvent::EDGE_LEFT));
    rule.advance_frame();
    rule.advance_frame();
    let scale = leaving_scale(0.8);
    let leaving = bounds(&rule, "sayfa 2");
    assert!(near(leaving.width(), 400.0 * scale, 1.0) && near(leaving.center().x, 200.0, 1.0), "{leaving:?}");
    // The one coming back: hidden (alpha 0: not drawn) at 80% of the scale the transition starts it at (its scale
    // in's 80%), about its center.
    let coming = bounds(&rule, "sayfa 1");
    assert!(near(coming.width(), 400.0 * 0.8 * 0.8, 1.0) && near(coming.center().x, 200.0, 1.0), "{coming:?}");
    let canvas = rule.draw();
    assert!(canvas.rect_colors.contains(&Color::Blue) && !canvas.rect_colors.contains(&Color::Red));
    state.animate_to(1);
    rule.wait_for_idle();
    assert!(!exists(&rule, "sayfa 2") && near(bounds(&rule, "sayfa 1").width(), 400.0, 0.5));
}

// ---- 1.6's TransitionSamples.kt --------------------------------------------------------------------------------
// (as written, in Rust; their setters of the target and the gesture's state aren't called by the samples)

#[kompozable]
fn HorizontalSharedAxisTransitionSample() {
    let target_screen = remember(|| mutable_int_state_of(1));
    let is_gesture_in_progress = remember(|| mutable_state_of(false));
    let back_event = remember(|| mutable_state_of(NavigationEvent::default()));

    // TODO(b/561731740): Replace this manual navigation setup with NavDisplay once it adopts
    //  MutableContentTransform, which provides built-in transition and back gesture handling.
    let transition_state = remember(|| DeferredTransitionState(target_screen.get()));
    let transition = remember_deferred_transition(transition_state.clone());

    let (state, gesture, target) = (transition_state.clone(), is_gesture_in_progress.clone(), target_screen.clone());
    LaunchedEffect((is_gesture_in_progress.get(), target_screen.get()), async move {
        if gesture.get() {
            state.defer(target.get());
        } else {
            DeferredTransitionState::animate_to(&state, target.get());
        }
    });

    let scrim_color = HorizontalSharedAxisNavigationTransitions.scrim_color();
    let density = LocalDensity.current();

    transition.DeferredAnimatedContent(
        transition_spec = |scope: &AnimatedContentTransitionScope<i32>| {
            if scope.target_state() > scope.initial_state() {
                HorizontalSharedAxisNavigationTransitions.forward_transform()
            } else {
                HorizontalSharedAxisNavigationTransitions.backward_transform()
            }
        },
        mutable_transform_spec = move |scope: &AnimatedContentTransitionScope<i32>| {
            if scope.initial_state() > scope.target_state() {
                let back_event = back_event.clone();
                Some(HorizontalSharedAxisNavigationTransitions.predictive_back_transform(
                    move || back_event.get(),
                    density,
                    scrim_color,
                ))
            } else {
                None
            }
        },
        content = |_: &AnimatedContentScope, screen: i32| {
            Surface(
                modifier = Modifier.fill_max_size(),
                color = if screen == 1 {
                    MaterialTheme::color_scheme().primary_container
                } else {
                    MaterialTheme::color_scheme().secondary_container
                },
                content = move || {
                    Box(
                        modifier = Modifier.fill_max_size().padding(16.dp()),
                        content_alignment = Alignment::Center,
                        content = move || {
                            Text(format!("Screen {screen}"), style = MaterialTheme::typography().headline_large);
                        },
                    );
                },
            );
        },
    );
}

#[kompozable]
fn FadeThroughTransitionSample() {
    let target_tab = remember(|| mutable_int_state_of(1));
    let is_gesture_in_progress = remember(|| mutable_state_of(false));
    let back_event = remember(|| mutable_state_of(NavigationEvent::default()));

    // TODO(b/561731740): Replace this manual navigation setup with NavDisplay once it adopts
    //  MutableContentTransform, which provides built-in transition and back gesture handling.
    let transition_state = remember(|| DeferredTransitionState(target_tab.get()));
    let transition = remember_deferred_transition(transition_state.clone());

    let (state, gesture, target) = (transition_state.clone(), is_gesture_in_progress.clone(), target_tab.clone());
    LaunchedEffect((is_gesture_in_progress.get(), target_tab.get()), async move {
        if gesture.get() {
            state.defer(target.get());
        } else {
            DeferredTransitionState::animate_to(&state, target.get());
        }
    });

    let density = LocalDensity.current();

    transition.DeferredAnimatedContent(
        transition_spec = |_: &AnimatedContentTransitionScope<i32>| FadeThroughNavigationTransitions.transform(),
        mutable_transform_spec = move |_: &AnimatedContentTransitionScope<i32>| {
            let back_event = back_event.clone();
            Some(FadeThroughNavigationTransitions.predictive_back_transform(move || back_event.get(), density))
        },
        content = |_: &AnimatedContentScope, tab: i32| {
            Surface(
                modifier = Modifier.fill_max_size(),
                color = if tab == 1 {
                    MaterialTheme::color_scheme().primary_container
                } else {
                    MaterialTheme::color_scheme().tertiary_container
                },
                content = move || {
                    Box(
                        modifier = Modifier.fill_max_size().padding(16.dp()),
                        content_alignment = Alignment::Center,
                        content = move || {
                            Text(format!("Tab {tab}"), style = MaterialTheme::typography().headline_large);
                        },
                    );
                },
            );
        },
    );
}

fn horizontal_shared_axis_transition_sample() {
    // Screen 1, in the primary container, its title in the middle.
    let rule = KompozTestRule::with_viewport(HorizontalSharedAxisTransitionSample, IntSize::new(400, 800));
    rule.wait_for_idle();
    rule.on_node_with_text("Screen 1").assert_exists();
    assert!(rule.draw().rect_colors.contains(&light_color_scheme().primary_container));
}

fn fade_through_transition_sample() {
    let rule = KompozTestRule::with_viewport(FadeThroughTransitionSample, IntSize::new(400, 800));
    rule.wait_for_idle();
    rule.on_node_with_text("Tab 1").assert_exists();
    assert!(rule.draw().rect_colors.contains(&light_color_scheme().primary_container));
}
