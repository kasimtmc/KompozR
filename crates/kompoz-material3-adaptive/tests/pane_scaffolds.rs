//! The three-pane scaffolds as Compose's adaptive-layout and adaptive-navigation 1.4.0-alpha03 have them: the C++
//! Kompoz's pane scaffold tests by name (written as a Compose user writes them: a navigator, the navigable scaffold,
//! its panes `AnimatedPane`s; where Compose's navigation differs from the C++'s, Compose's is asserted and said), and
//! Compose's behaviour of the values, directives, strategies, navigators, levitated panes and preferred sizes, and
//! 1.4's drag-to-resize levitated panes, pane margins, focus directive and navigators snapping to a new directive.

#![allow(non_snake_case, non_upper_case_globals, deprecated)]

#[path = "../../kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_coroutines::{CoroutineScope, remember_coroutine_scope};
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_material3::prelude::*;
use kompoz_material3_adaptive::prelude::*;
use kompoz_runtime::*;
use kompoz_test::KompozTestRule;
use kompoz_ui::input::{Key, KeyModifiers, PointerType};
use kompoz_ui::layout::{Layout, RectRulers, measure_policy};
use kompoz_ui::platform::LocalLayoutDirection;
use kompoz_ui::*;
use std::cell::RefCell;
use std::rc::Rc;

tests!(
    list_detail_pane_scaffold_shows_one_pane_or_two,
    supporting_pane_scaffold_puts_its_supporting_pane_at_the_end_or_slides_it_in,
    scaffold_values_follow_the_strategies_and_the_destinations,
    directives_follow_the_window,
    navigators_go_back_by_their_behavior_and_come_back_saved,
    a_levitated_pane_floats_over_the_others_behind_its_scrim,
    preferred_widths_size_the_panes,
    a_resizable_levitated_pane_follows_its_handle,
    panes_keep_inside_their_margins,
    the_focus_follows_the_destination_unless_the_directive_says_not,
    a_navigator_snaps_to_a_new_directive,
);

type Slot<T> = Rc<RefCell<Option<T>>>;

/// Waits for idle with the clock advancing on its own (Compose's `mainClock.autoAdvance = true; waitForIdle()`):
/// what a test stepping the clock by hand does to let the animations run their course; its `auto_advance` put
/// back after.
fn finish_animations(rule: &KompozTestRule) {
    let clock = rule.main_clock();
    let was = clock.auto_advance();
    clock.set_auto_advance(true);
    rule.wait_for_idle();
    clock.set_auto_advance(was);
}

fn slot<T>() -> Slot<T> {
    Rc::new(RefCell::new(None))
}

fn get<T: Clone>(s: &Slot<T>) -> T {
    s.borrow().clone().expect("set by the composition")
}

fn launch(scope: &Slot<CoroutineScope>, f: impl std::future::Future + 'static) {
    named_args!(get(scope).launch(async move {
        f.await;
    }));
}

fn bounds(rule: &KompozTestRule, tag: &str) -> Rect {
    rule.on_node_with_tag(tag).get_unclipped_bounds_in_root()
}

fn text_bounds(rule: &KompozTestRule, text: &str) -> Rect {
    named_args!(rule.on_node_with_text(text)).get_unclipped_bounds_in_root()
}

fn has_text(rule: &KompozTestRule, text: &str) -> bool {
    named_args!(rule.on_node_with_text(text)).exists()
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.5
}

fn tap(rule: &KompozTestRule, p: Offset) {
    rule.host().pointer_down(p, -1, 0, PointerType::Touch);
    rule.advance_frame();
    rule.host().pointer_up(p, -1, 0);
    rule.advance_frame();
}

/// Escape pressed: back, from the root.
fn escape(rule: &KompozTestRule) -> bool {
    rule.host().key_down(Key::Escape, KeyModifiers::default())
}

type Navigator = Rc<dyn ThreePaneScaffoldNavigator<i32>>;

/// The C++'s list-detail scaffold of five cities, as Compose writes it.
#[kompozable]
fn Cities(nav: Slot<Navigator>, scope_out: Slot<CoroutineScope>) {
    let n = remember_list_detail_pane_scaffold_navigator::<i32>();
    *nav.borrow_mut() = Some(n.clone());
    let scope = remember_coroutine_scope();
    *scope_out.borrow_mut() = Some(scope.clone());
    let detail = n.clone();
    NavigableListDetailPaneScaffold(
        n.clone(),
        list_pane = move |pane: &ThreePaneScaffoldPaneScope| {
            let (n, scope) = (n.clone(), scope.clone());
            pane.AnimatedPane(
                content = move |_: &AnimatedPaneScope| {
                    let (n, scope) = (n.clone(), scope.clone());
                    Column(
                        content = move || {
                            for i in 0..5 {
                                let (n, scope) = (n.clone(), scope.clone());
                                Text(
                                    format!("Şehir {i}"),
                                    modifier = Modifier
                                        .clickable(
                                            on_click = move || {
                                                named_args!(scope.launch(
                                                    n.navigate_to(ListDetailPaneScaffoldRole::Detail, Some(i))
                                                ));
                                            },
                                        )
                                        .test_tag(format!("liste{i}")),
                                );
                            }
                        },
                    );
                },
            );
        },
        detail_pane = move |pane: &ThreePaneScaffoldPaneScope| {
            let n = detail.clone();
            pane.AnimatedPane(
                content = move |_: &AnimatedPaneScope| {
                    let item = n.current_destination().and_then(|d| d.content_key);
                    Text(
                        item.map_or("Seçilmedi".to_string(), |i| format!("Ayrıntı {i}")),
                        modifier = Modifier.test_tag("ayrıntı"),
                    );
                },
            );
        },
    );
}

fn list_detail_pane_scaffold_shows_one_pane_or_two() {
    let (nav, scope): (Slot<Navigator>, Slot<CoroutineScope>) = (slot(), slot());
    let (n, s) = (nav.clone(), scope.clone());
    let rule =
        KompozTestRule::with_viewport(kompozable_lambda!(move || Cities(n.clone(), s.clone())), IntSize::new(400, 800));
    // Compact: one pane at a time.
    let navigator = get(&nav);
    // (the clock by hand: the checks on the way see the panes sliding)
    rule.main_clock().set_auto_advance(false);
    assert!(rule.on_node_with_tag("liste0").exists() && !rule.on_node_with_tag("ayrıntı").exists());
    assert!(!navigator.can_navigate_back_with(BackNavigationBehavior::PopUntilScaffoldValueChange));
    let third = bounds(&rule, "liste3");
    tap(&rule, Offset::new(third.left + 10.0, (third.top + third.bottom) / 2.0));
    rule.advance_time_by(48);
    assert!(text_bounds(&rule, "Ayrıntı 3").left > 10.0, "sliding in from the end");
    finish_animations(&rule);
    assert!(!rule.on_node_with_tag("liste0").exists() && near(text_bounds(&rule, "Ayrıntı 3").left, 0.0));
    let current = navigator.current_destination().unwrap();
    assert!(navigator.can_navigate_back_with(BackNavigationBehavior::PopUntilScaffoldValueChange));
    assert_eq!((current.pane, current.content_key), (ListDetailPaneScaffoldRole::Detail, Some(3)));
    // Another detail: in place, no slide (the scaffold's value is the same).
    launch(&scope, navigator.navigate_to_with(ListDetailPaneScaffoldRole::Detail, Some(4)));
    rule.advance_frame();
    assert!(!has_text(&rule, "Ayrıntı 3") && near(text_bounds(&rule, "Ayrıntı 4").left, 0.0));
    // (Compose's default back pops until the scaffold's value changes — to the list at once; the C++'s back went to
    // the previous detail first: `PopLatest` does that.)
    assert_eq!(
        navigator.peek_previous_scaffold_value_with(BackNavigationBehavior::PopUntilScaffoldValueChange).secondary,
        PaneAdaptedValue::Expanded
    );
    launch(&scope, navigator.navigate_back_with(BackNavigationBehavior::PopLatest));
    finish_animations(&rule);
    assert!(has_text(&rule, "Ayrıntı 3"));
    // Back: the list again, coming in from the start while the detail leaves. (Compose's leaving pane takes no
    // interaction: its semantics are cleared — the C++ found its old text there.)
    assert!(escape(&rule));
    rule.advance_frame();
    rule.advance_time_by(48);
    assert!(!has_text(&rule, "Ayrıntı 3") && !has_text(&rule, "Seçilmedi"));
    assert!(bounds(&rule, "liste0").left < -10.0);
    finish_animations(&rule);
    assert!(rule.on_node_with_tag("liste0").exists() && !rule.on_node_with_tag("ayrıntı").exists());
    assert!(!navigator.can_navigate_back_with(BackNavigationBehavior::PopUntilScaffoldValueChange));
    assert!(!escape(&rule), "nothing to go back to: the platform's back");
    drop(rule);

    // Expanded: side by side, the list 360 dp, the detail after the 24 dp spacer.
    let (n, s) = (nav.clone(), scope.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || Cities(n.clone(), s.clone())),
        IntSize::new(1000, 800),
    );
    let navigator = get(&nav);
    assert!(rule.on_node_with_tag("liste0").exists() && has_text(&rule, "Seçilmedi"));
    assert!(near(bounds(&rule, "ayrıntı").left, 360.0 + 24.0));
    rule.on_node_with_tag("liste2").perform_click();
    finish_animations(&rule);
    assert!(has_text(&rule, "Ayrıntı 2") && rule.on_node_with_tag("liste0").exists());
    launch(&scope, navigator.navigate_to_with(ListDetailPaneScaffoldRole::Detail, Some(4)));
    finish_animations(&rule);
    assert!(has_text(&rule, "Ayrıntı 4"));
    // (Both panes stay shown whatever the destination: back by the content — Compose's PopUntilContentChange — to
    // the previous detail, as the C++'s back; the default back has nothing to go back to and clears the history.)
    assert!(!navigator.can_navigate_back_with(BackNavigationBehavior::PopUntilScaffoldValueChange));
    launch(&scope, navigator.navigate_back_with(BackNavigationBehavior::PopUntilContentChange));
    finish_animations(&rule);
    assert!(has_text(&rule, "Ayrıntı 2"));
    launch(&scope, navigator.navigate_back_with(BackNavigationBehavior::PopUntilContentChange));
    finish_animations(&rule);
    assert!(has_text(&rule, "Seçilmedi") && !navigator.can_navigate_back_with(BackNavigationBehavior::PopLatest));
}

/// The C++'s supporting pane scaffold: an article and its related item.
#[kompozable]
fn Article(nav: Slot<Navigator>, scope_out: Slot<CoroutineScope>) {
    let n = remember_supporting_pane_scaffold_navigator::<i32>();
    *nav.borrow_mut() = Some(n.clone());
    let scope = remember_coroutine_scope();
    *scope_out.borrow_mut() = Some(scope.clone());
    let supporting = n.clone();
    NavigableSupportingPaneScaffold(
        n.clone(),
        main_pane = move |pane: &ThreePaneScaffoldPaneScope| {
            let (n, scope) = (n.clone(), scope.clone());
            pane.AnimatedPane(
                content = move |_: &AnimatedPaneScope| {
                    let (n, scope) = (n.clone(), scope.clone());
                    Column(
                        content = move || {
                            Text("Makale", modifier = Modifier.test_tag("ana"));
                            let (n, scope) = (n.clone(), scope.clone());
                            Text(
                                "İlgili",
                                modifier = Modifier
                                    .clickable(
                                        on_click = move || {
                                            named_args!(scope.launch(
                                                n.navigate_to(SupportingPaneScaffoldRole::Supporting, Some(7))
                                            ));
                                        },
                                    )
                                    .test_tag("aç"),
                            );
                        },
                    );
                },
            );
        },
        supporting_pane = move |pane: &ThreePaneScaffoldPaneScope| {
            let n = supporting.clone();
            pane.AnimatedPane(
                content = move |_: &AnimatedPaneScope| {
                    let item = n.current_destination().and_then(|d| d.content_key);
                    Text(
                        item.map_or("Destek".to_string(), |i| format!("Destek {i}")),
                        modifier = Modifier.test_tag("destek"),
                    );
                },
            );
        },
    );
}

fn supporting_pane_scaffold_puts_its_supporting_pane_at_the_end_or_slides_it_in() {
    let (nav, scope): (Slot<Navigator>, Slot<CoroutineScope>) = (slot(), slot());
    let (n, s) = (nav.clone(), scope.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || Article(n.clone(), s.clone())),
        IntSize::new(400, 800),
    );
    let navigator = get(&nav);
    // (the clock by hand: the check on the way sees the pane sliding in)
    rule.main_clock().set_auto_advance(false);
    // Compact (a medium height: one vertical partition, no reflow): the main pane.
    assert!(rule.on_node_with_tag("ana").exists() && !rule.on_node_with_tag("destek").exists());
    assert!(!navigator.can_navigate_back_with(BackNavigationBehavior::PopUntilScaffoldValueChange));
    let open = bounds(&rule, "aç");
    tap(&rule, open.center());
    rule.advance_time_by(48);
    assert!(text_bounds(&rule, "Destek 7").left > 10.0, "sliding in from the end");
    finish_animations(&rule);
    assert!(!rule.on_node_with_tag("ana").exists() && near(text_bounds(&rule, "Destek 7").left, 0.0));
    let current = navigator.current_destination().unwrap();
    assert_eq!((current.pane, current.content_key), (SupportingPaneScaffoldRole::Supporting, Some(7)));
    assert!(escape(&rule), "back: the main pane again");
    finish_animations(&rule);
    assert!(rule.on_node_with_tag("ana").exists() && !rule.on_node_with_tag("destek").exists());
    assert!(!navigator.can_navigate_back_with(BackNavigationBehavior::PopUntilScaffoldValueChange));
    drop(rule);

    // Expanded: side by side, the supporting pane at the end.
    let (n, s) = (nav.clone(), scope.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || Article(n.clone(), s.clone())),
        IntSize::new(1000, 800),
    );
    let navigator = get(&nav);
    assert!(rule.on_node_with_tag("ana").exists() && has_text(&rule, "Destek"));
    assert!(near(bounds(&rule, "destek").left, 1000.0 - 360.0) && near(bounds(&rule, "ana").left, 0.0));
    launch(&scope, navigator.navigate_to_with(SupportingPaneScaffoldRole::Supporting, Some(3)));
    finish_animations(&rule);
    assert!(has_text(&rule, "Destek 3") && rule.on_node_with_tag("ana").exists());
    drop(rule);

    // Two panes asked for on a medium width (Compose's calculatePaneScaffoldDirectiveWithTwoPanesOnMediumWidth: 24 dp
    // apart), the supporting pane 200 dp; right to left, the supporting one on the left.
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(|| {
            KompozitionLocalProvider(&[LocalLayoutDirection.provides(LayoutDirection::Rtl)], || {
                let directive = named_args!(calculate_pane_scaffold_directive_with_two_panes_on_medium_width(
                    &current_window_adaptive_info()
                ));
                let n: Navigator = remember_supporting_pane_scaffold_navigator(scaffold_directive = directive);
                NavigableSupportingPaneScaffold(
                    n,
                    main_pane = |pane: &ThreePaneScaffoldPaneScope| {
                        pane.AnimatedPane(
                            modifier = Modifier.test_tag("ana"),
                            content = |_: &AnimatedPaneScope| {
                                Text("Makale");
                            },
                        );
                    },
                    supporting_pane = |pane: &ThreePaneScaffoldPaneScope| {
                        let modifier = pane.preferred_width(Modifier.test_tag("destek"), 200.dp());
                        pane.AnimatedPane(modifier = modifier, content = |_: &AnimatedPaneScope| Text("Destek"));
                    },
                );
            });
        }),
        IntSize::new(600, 800),
    );
    let (supporting, main) = (bounds(&rule, "destek"), bounds(&rule, "ana"));
    assert_eq!(supporting, Rect::new(0.0, 0.0, 200.0, 800.0));
    assert_eq!(main, Rect::new(224.0, 0.0, 600.0, 800.0));
}

fn scaffold_values_follow_the_strategies_and_the_destinations() {
    let hide = || ThreePaneScaffoldAdaptStrategies(AdaptStrategy::Hide, AdaptStrategy::Hide, AdaptStrategy::Hide);
    let item = |pane| ThreePaneScaffoldDestinationItem::<i32> { pane, content_key: None };
    let (p, s, t) = (ThreePaneScaffoldRole::Primary, ThreePaneScaffoldRole::Secondary, ThreePaneScaffoldRole::Tertiary);
    let (e, h) = (PaneAdaptedValue::Expanded, PaneAdaptedValue::Hidden);
    // No destination: by priority, as many as there are partitions.
    let one = calculate_three_pane_scaffold_value(1, &hide(), &[] as &[ThreePaneScaffoldDestinationItem<i32>]);
    assert_eq!(one, ThreePaneScaffoldValue(e.clone(), h.clone(), h.clone()));
    let two = calculate_three_pane_scaffold_value(2, &hide(), &[] as &[ThreePaneScaffoldDestinationItem<i32>]);
    assert_eq!(two, ThreePaneScaffoldValue(e.clone(), e.clone(), h.clone()));
    // The destinations first, from the most recent.
    let history = [item(s), item(t)];
    let value = calculate_three_pane_scaffold_value(2, &hide(), &history);
    assert_eq!(value, ThreePaneScaffoldValue(h.clone(), e.clone(), e.clone()));
    let current = calculate_three_pane_scaffold_value_of_destination(1, &hide(), Some(&item(t)));
    assert_eq!(current, ThreePaneScaffoldValue(h.clone(), h.clone(), e.clone()));
    // Reflow: only in one horizontal partition of more vertical ones, under an expanded pane.
    let reflow = ThreePaneScaffoldAdaptStrategies(AdaptStrategy::Hide, AdaptStrategy::reflow(p), AdaptStrategy::Hide);
    let reflowed =
        named_args!(calculate_three_pane_scaffold_value(1, &reflow, &[item(s)], max_vertical_partitions = 2));
    assert_eq!(reflowed, ThreePaneScaffoldValue(e.clone(), PaneAdaptedValue::reflowed(p), h.clone()));
    assert_eq!(reflowed.secondary.to_string(), "PaneAdaptedValue[Reflowed to Primary]");
    let not_reflowed = calculate_three_pane_scaffold_value(1, &reflow, &[item(s)]);
    assert_eq!(not_reflowed, ThreePaneScaffoldValue(h.clone(), e.clone(), h.clone()));
    // Levitate: the current destination levitated, the rest as without it; elsewhere hidden.
    let scrim: Rc<dyn Fn()> = Rc::new(|| {});
    let levitate = ThreePaneScaffoldAdaptStrategies(
        AdaptStrategy::Hide,
        AdaptStrategy::Hide,
        AdaptStrategy::levitate(Alignment::BottomCenter, Some(scrim.clone()), None),
    );
    let levitated = calculate_three_pane_scaffold_value(2, &levitate, &[item(s), item(t)]);
    assert_eq!(levitated.tertiary, PaneAdaptedValue::levitated(Alignment::BottomCenter, Some(scrim.clone()), None));
    assert_ne!(levitated.tertiary, PaneAdaptedValue::levitated(Alignment::BottomCenter, Some(Rc::new(|| {})), None));
    assert_eq!((levitated.primary.clone(), levitated.secondary.clone()), (e.clone(), e.clone()));
    let away = calculate_three_pane_scaffold_value(2, &levitate, &[item(t), item(s)]);
    assert_eq!(away.tertiary, h);
    // Strategies' helpers and texts.
    let only = AdaptStrategy::levitate(Alignment::Center, None, None);
    assert_eq!(only.only_if(false), AdaptStrategy::Hide);
    assert_eq!(only.only_if_single_pane(&PaneScaffoldDirective::Default()), only);
    assert_eq!(AdaptStrategy::Hide.to_string(), "AdaptStrategy[Hide]");
    assert_eq!(AdaptStrategy::reflow(p).to_string(), "AdaptStrategy[Reflow to Primary]");
    assert_eq!(
        two.to_string(),
        "ThreePaneScaffoldValue(primary=PaneAdaptedValue[Expanded], secondary=PaneAdaptedValue[Expanded], \
         tertiary=PaneAdaptedValue[Hidden])"
    );
    // The defaults of the two scaffolds.
    assert_eq!(*named_args!(SupportingPaneScaffoldDefaults.adapt_strategies()).get(s), AdaptStrategy::reflow(p));
    assert_eq!(*named_args!(ListDetailPaneScaffoldDefaults.adapt_strategies()).get(s), AdaptStrategy::Hide);
    assert_eq!(
        (ListDetailPaneScaffoldRole::List, ListDetailPaneScaffoldRole::Detail, SupportingPaneScaffoldRole::Supporting),
        (s, p, s)
    );
}

fn directives_follow_the_window() {
    let info = |w: f32, h: f32, posture: Posture| {
        WindowAdaptiveInfo(
            named_args!(WindowSizeClass::BREAKPOINTS_V2().compute_window_size_class_of_float(w, h)),
            posture,
        )
    };
    let compact = calculate_pane_scaffold_directive(&info(400.0, 800.0, Posture()));
    assert_eq!(compact, PaneScaffoldDirective::Default());
    let tall = calculate_pane_scaffold_directive(&info(700.0, 1000.0, Posture()));
    assert_eq!((tall.max_horizontal_partitions, tall.max_vertical_partitions), (1, 2));
    assert_eq!(tall.vertical_partition_spacer_size, 24.dp());
    let expanded = calculate_pane_scaffold_directive(&info(1000.0, 800.0, Posture()));
    assert_eq!((expanded.max_horizontal_partitions, expanded.horizontal_partition_spacer_size), (2, 24.dp()));
    let large = calculate_pane_scaffold_directive(&info(1300.0, 800.0, Posture()));
    assert_eq!((large.max_horizontal_partitions, large.default_pane_preferred_width), (3, 412.dp()));
    let medium = calculate_pane_scaffold_directive_with_two_panes_on_medium_width(&info(700.0, 1000.0, Posture()));
    assert_eq!((medium.max_horizontal_partitions, medium.max_vertical_partitions), (2, 1));
    // Hinges: separating vertical ones excluded by default; never avoided by NeverAvoid.
    let hinge = HingeInfo(Rect::new(390.0, 0.0, 410.0, 800.0), false, true, true, false);
    let tabletop = named_args!(Posture(is_tabletop = true, hinge_list = vec![hinge]));
    let folded = calculate_pane_scaffold_directive(&info(1000.0, 800.0, tabletop.clone()));
    assert_eq!((folded.excluded_bounds.clone(), folded.max_vertical_partitions), (vec![hinge.bounds], 2));
    let never = named_args!(calculate_pane_scaffold_directive(
        &info(1000.0, 800.0, tabletop),
        vertical_hinge_policy = HingePolicy::NeverAvoid
    ));
    assert!(never.excluded_bounds.is_empty());
    assert_eq!(HingePolicy::AvoidSeparating.to_string(), "HingePolicy.AvoidOccludingAndSeparating");
    let copy = named_args!(expanded.copy(max_horizontal_partitions = 1));
    assert_eq!((copy.max_horizontal_partitions, copy.horizontal_partition_spacer_size), (1, 24.dp()));
    assert_eq!(
        PaneScaffoldDirective::Default().to_string(),
        "PaneScaffoldDirective(maxHorizontalPartitions=1, horizontalPartitionSpacerSize=0.0.dp, maxVerticalPartitions=1, \
         verticalPartitionSpacerSize=0.0.dp, defaultPanePreferredWidth=360.0.dp, defaultPanePreferredHeight=420.0.dp, \
         number of excluded bounds=0)"
    );
}

fn navigators_go_back_by_their_behavior_and_come_back_saved() {
    let (nav, scope): (Slot<Navigator>, Slot<CoroutineScope>) = (slot(), slot());
    // (one composable for both compositions: the saved values are found by their place in it)
    fn saved_cities(
        registry: &SaveableStateRegistry,
        nav: &Slot<Navigator>,
        scope: &Slot<CoroutineScope>,
    ) -> KompozTestRule {
        let (n, s, r) = (nav.clone(), scope.clone(), registry.clone());
        KompozTestRule::with_viewport(
            kompozable_lambda!(move || {
                let (n, s) = (n.clone(), s.clone());
                ProvideSaveableStateRegistry(&r, move || Cities(n.clone(), s.clone()));
            }),
            IntSize::new(400, 800),
        )
    }
    let registry = SaveableStateRegistry::new(None);
    let rule = saved_cities(&registry, &nav, &scope);
    let navigator = get(&nav);
    for (pane, key) in [(ListDetailPaneScaffoldRole::Detail, 1), (ListDetailPaneScaffoldRole::Detail, 2)] {
        launch(&scope, navigator.navigate_to_with(pane, Some(key)));
        rule.wait_for_idle();
    }
    launch(&scope, navigator.navigate_to_with(ListDetailPaneScaffoldRole::Extra, Some(2)));
    rule.wait_for_idle();
    // History: List, Detail 1, Detail 2, Extra 2.
    use BackNavigationBehavior as B;
    let peek = |b| navigator.peek_previous_scaffold_value_with(b);
    assert_eq!(peek(B::PopLatest).primary, PaneAdaptedValue::Expanded);
    assert_eq!(peek(B::PopUntilCurrentDestinationChange).primary, PaneAdaptedValue::Expanded);
    assert_eq!(peek(B::PopUntilScaffoldValueChange).primary, PaneAdaptedValue::Expanded);
    assert_eq!(B::PopUntilContentChange.to_string(), "PopUntilContentChange");
    assert!(navigator.is_destination_history_aware());
    // Saved: the history comes back.
    let saved = registry.perform_save();
    drop(rule);
    let _rule = saved_cities(&SaveableStateRegistry::new(Some(&saved)), &nav, &scope);
    let back = get(&nav);
    assert!(!Rc::ptr_eq(&back, &navigator));
    let current = back.current_destination().unwrap();
    assert_eq!((current.pane, current.content_key), (ListDetailPaneScaffoldRole::Extra, Some(2)));
    launch(&scope, back.navigate_back_with(B::PopUntilCurrentDestinationChange));
    _rule.wait_for_idle();
    assert_eq!(back.current_destination().unwrap().content_key, Some(2));
    launch(&scope, back.navigate_back_with(B::PopLatest));
    _rule.wait_for_idle();
    assert_eq!(back.current_destination().unwrap().content_key, Some(1));
}

fn a_levitated_pane_floats_over_the_others_behind_its_scrim() {
    let (nav, scope): (Slot<Navigator>, Slot<CoroutineScope>) = (slot(), slot());
    let (n, s) = (nav.clone(), scope.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let scope = remember_coroutine_scope();
            *s.borrow_mut() = Some(scope.clone());
            let (n_scrim, scrim_scope) = (n.clone(), scope.clone());
            let navigator: Slot<Navigator> = n.clone();
            let scrim: Rc<dyn Fn()> = remember(move || {
                let (n, scope) = (n_scrim.clone(), scrim_scope.clone());
                Rc::new(move || {
                    let (n, scope) = (n.clone(), scope.clone());
                    LevitatedPaneScrim(
                        modifier = Modifier.test_tag("perde"),
                        on_click = Rc::new(move || {
                            let back = get(&n).navigate_back_with(BackNavigationBehavior::PopUntilScaffoldValueChange);
                            named_args!(scope.launch(async move {
                                back.await;
                            }));
                        }),
                    );
                }) as Rc<dyn Fn()>
            });
            let strategies = named_args!(ListDetailPaneScaffoldDefaults.adapt_strategies(
                extra_pane_adapt_strategy = AdaptStrategy::levitate(Alignment::Center, Some(scrim), None)
            ));
            let nv: Navigator = remember_list_detail_pane_scaffold_navigator(adapt_strategies = strategies);
            *navigator.borrow_mut() = Some(nv.clone());
            NavigableListDetailPaneScaffold(
                nv,
                list_pane = |pane: &ThreePaneScaffoldPaneScope| {
                    pane.AnimatedPane(modifier = Modifier.test_tag("liste"), content = |_: &AnimatedPaneScope| {});
                },
                detail_pane = |pane: &ThreePaneScaffoldPaneScope| {
                    pane.AnimatedPane(modifier = Modifier.test_tag("ayrıntı"), content = |_: &AnimatedPaneScope| {});
                },
                extra_pane = Some(Rc::new(|pane: &ThreePaneScaffoldPaneScope| {
                    let modifier =
                        pane.preferred_height(pane.preferred_width(Modifier.test_tag("ek"), 300.dp()), 200.dp());
                    pane.AnimatedPane(modifier = modifier, content = |_: &AnimatedPaneScope| Text("Ek"));
                }) as ThreePanePane),
            );
        }),
        IntSize::new(1000, 800),
    );
    let navigator = get(&nav);
    assert!(!rule.on_node_with_tag("ek").exists());
    launch(&scope, navigator.navigate_to_with(ListDetailPaneScaffoldRole::Extra, None));
    rule.wait_for_idle();
    // Levitated in the middle, 300 × 200, over the two expanded panes, the scrim over the whole scaffold. (The panes
    // under it take no interaction, their semantics cleared: since 1.4 the pane's modifier — its test tag — is on
    // its content, cleared with it.)
    assert_eq!(bounds(&rule, "ek"), Rect::new(350.0, 300.0, 650.0, 500.0));
    assert!(!rule.on_node_with_tag("liste").exists() && !rule.on_node_with_tag("ayrıntı").exists());
    assert_eq!(bounds(&rule, "perde"), Rect::new(0.0, 0.0, 1000.0, 800.0));
    assert_eq!(
        navigator.scaffold_value().tertiary.to_string().split(" with").next(),
        Some("PaneAdaptedValue[Levitated")
    );
    // Clicking the scrim goes back: the pane and its scrim leave.
    rule.on_node_with_tag("perde").perform_click();
    rule.wait_for_idle();
    assert!(!rule.on_node_with_tag("ek").exists() && !rule.on_node_with_tag("perde").exists());
    assert!(rule.on_node_with_tag("liste").exists() && rule.on_node_with_tag("ayrıntı").exists());
    assert_eq!(LevitatedPaneScrimDefaults::Color, Color::new(0.0, 0.0, 0.0, 0.32));
}

fn preferred_widths_size_the_panes() {
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(|| {
            let n = remember_list_detail_pane_scaffold_navigator::<i32>();
            NavigableListDetailPaneScaffold(
                n,
                list_pane = |pane: &ThreePaneScaffoldPaneScope| {
                    let modifier = pane.preferred_width_proportion(Modifier.test_tag("liste"), 0.5);
                    pane.AnimatedPane(modifier = modifier, content = |_: &AnimatedPaneScope| {});
                },
                detail_pane = |pane: &ThreePaneScaffoldPaneScope| {
                    let modifier = pane.preferred_width(Modifier.test_tag("ayrıntı"), 200.dp());
                    pane.AnimatedPane(modifier = modifier, content = |_: &AnimatedPaneScope| {});
                },
            );
        }),
        IntSize::new(1000, 800),
    );
    // The list half of the scaffold (500), the detail 200 dp and the rest (the highest priority's): 476.
    assert!(near(bounds(&rule, "liste").width(), 500.0));
    assert!(near(bounds(&rule, "ayrıntı").left, 524.0) && near(bounds(&rule, "ayrıntı").width(), 476.0));
}

/// A list-detail scaffold whose extra pane levitates at the bottom, resizable by `state`'s drag-to-resize state
/// (made in the composition: Compose's `rememberDragToResizeState(DockedEdge.Bottom, minSize = 100.dp)`), its
/// `AnimatedPane` with a handle when `with_handle`.
#[kompozable]
fn ResizableExtra(nav: Slot<Navigator>, scope_out: Slot<CoroutineScope>, with_handle: bool) {
    *scope_out.borrow_mut() = Some(remember_coroutine_scope());
    let state = remember_drag_to_resize_state(DockedEdge::Bottom, min_size = 100.dp());
    let strategies = named_args!(ListDetailPaneScaffoldDefaults.adapt_strategies(
        extra_pane_adapt_strategy = AdaptStrategy::levitate(Alignment::BottomCenter, None, Some(state))
    ));
    let n: Navigator = remember_list_detail_pane_scaffold_navigator(adapt_strategies = strategies);
    *nav.borrow_mut() = Some(n.clone());
    NavigableListDetailPaneScaffold(
        n,
        list_pane = |pane: &ThreePaneScaffoldPaneScope| {
            pane.AnimatedPane(content = |_: &AnimatedPaneScope| {});
        },
        detail_pane = |pane: &ThreePaneScaffoldPaneScope| {
            pane.AnimatedPane(content = |_: &AnimatedPaneScope| {});
        },
        extra_pane = Some(Rc::new(move |pane: &ThreePaneScaffoldPaneScope| {
            let modifier = pane.preferred_height(Modifier.test_tag("ek"), 300.dp());
            let handle: Option<Rc<dyn Fn(DragToResizeState)>> = if with_handle {
                Some(Rc::new(|_: DragToResizeState| {
                    Box(modifier = Modifier.size_wh(40.dp(), 10.dp()).test_tag("tutamak"))
                }))
            } else {
                None
            };
            pane.AnimatedPane(
                modifier = modifier,
                drag_to_resize_handle = handle,
                shape = std::sync::Arc::new(RoundedCornerShape(16.dp())),
                content = |_: &AnimatedPaneScope| Text("Ek", modifier = Modifier.test_tag("ek-metin")),
            );
        }) as ThreePanePane),
    );
}

/// 1.4: a levitated pane with a drag-to-resize state shows its `AnimatedPane`'s handle above its content; dragging
/// the handle resizes the pane from the edge it is docked to, clicking it goes expanded (the scaffold's height),
/// collapsed (its minimum), then back to its size. Without a handle, the whole pane clicks to resize.
fn a_resizable_levitated_pane_follows_its_handle() {
    let (nav, scope): (Slot<Navigator>, Slot<CoroutineScope>) = (slot(), slot());
    let (n, s) = (nav.clone(), scope.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || ResizableExtra(n.clone(), s.clone(), true)),
        IntSize::new(1000, 800),
    );
    let navigator = get(&nav);
    launch(&scope, navigator.navigate_to_with(ListDetailPaneScaffoldRole::Extra, None));
    finish_animations(&rule);
    // (the pane's content, which its test tag is on, merged into the pane's clickables: unmerged)
    let ek = |rule: &KompozTestRule| {
        named_args!(rule.on_node_with_tag("ek", use_unmerged_tree = true)).get_unclipped_bounds_in_root()
    };
    // At the bottom in the middle: the default width (360), its preferred height (300), the handle centered on top
    // of the content.
    assert_eq!(ek(&rule), Rect::new(320.0, 500.0, 680.0, 800.0));
    // (the handle's clickable box merges it: unmerged)
    let handle = || named_args!(rule.on_node_with_tag("tutamak", use_unmerged_tree = true));
    assert_eq!(handle().get_unclipped_bounds_in_root(), Rect::new(480.0, 500.0, 520.0, 510.0));
    let text = |rule: &KompozTestRule| {
        named_args!(rule.on_node_with_tag("ek-metin", use_unmerged_tree = true)).get_unclipped_bounds_in_root()
    };
    assert_eq!(text(&rule).top, 510.0);
    // Dragged up: taller (by the drag past the touch slop), still at the bottom.
    handle().perform_touch_input(|t| t.swipe_with(Offset::new(20.0, 5.0), Offset::new(20.0, -145.0), 200));
    finish_animations(&rule);
    let dragged = ek(&rule);
    assert!(dragged.top < 380.0 && dragged.top > 340.0 && dragged.bottom == 800.0, "{dragged:?}");
    // Clicked: expanded to the scaffold's height, then collapsed to 100 dp, then back to the dragged size.
    handle().perform_click();
    finish_animations(&rule);
    assert_eq!(ek(&rule), Rect::new(320.0, 0.0, 680.0, 800.0));
    handle().perform_click();
    finish_animations(&rule);
    assert_eq!(ek(&rule), Rect::new(320.0, 700.0, 680.0, 800.0));
    handle().perform_click();
    finish_animations(&rule);
    assert!(near(ek(&rule).top, dragged.top), "{:?}", ek(&rule));
    drop(rule);

    // Without a handle: no handle shown, the pane itself clicks to resize.
    let (n, s) = (nav.clone(), scope.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || ResizableExtra(n.clone(), s.clone(), false)),
        IntSize::new(1000, 800),
    );
    let navigator = get(&nav);
    launch(&scope, navigator.navigate_to_with(ListDetailPaneScaffoldRole::Extra, None));
    finish_animations(&rule);
    assert!(!named_args!(rule.on_node_with_tag("tutamak", use_unmerged_tree = true)).exists());
    assert_eq!(text(&rule).top, 500.0);
    named_args!(rule.on_node_with_tag("ek-metin", use_unmerged_tree = true)).perform_click();
    finish_animations(&rule);
    assert_eq!(ek(&rule), Rect::new(320.0, 0.0, 680.0, 800.0));
}

/// 1.4's `paneMargins` on the panes' scope: the pane kept inside fixed margins and rulers' insets (a ruler of an
/// ancestor's), the rest of the pane's modifier (the padding) on its content.
fn panes_keep_inside_their_margins() {
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(|| {
            let rulers = remember(RectRulers::new);
            let (inner, provided) = (rulers.clone(), rulers.clone());
            Layout(
                content = move || {
                    let rulers = inner.clone();
                    let n = remember_list_detail_pane_scaffold_navigator::<i32>();
                    NavigableListDetailPaneScaffold(
                        n,
                        list_pane = move |pane: &ThreePaneScaffoldPaneScope| {
                            let modifier = pane.pane_margins_with_fixed_margins(
                                Modifier.test_tag("liste").padding(8.dp()),
                                PaddingValues::new(16.dp(), 20.dp(), 0.dp(), 0.dp()),
                                std::slice::from_ref(&rulers),
                            );
                            pane.AnimatedPane(
                                modifier = modifier,
                                content =
                                    |_: &AnimatedPaneScope| Box(modifier = Modifier.fill_max_size().test_tag("içerik")),
                            );
                        },
                        detail_pane = |pane: &ThreePaneScaffoldPaneScope| {
                            pane.AnimatedPane(
                                modifier = Modifier.test_tag("ayrıntı"),
                                content = |_: &AnimatedPaneScope| {},
                            );
                        },
                    );
                },
                measure_policy = measure_policy(move |ms, measurables, c| {
                    let p = measurables[0].measure(c);
                    let r = provided.clone();
                    ms.layout_with_rulers(
                        c.max_width,
                        c.max_height,
                        move |rs| rs.provides(r.bottom.clone(), 700.0),
                        move |pl| pl.place(&p, 0, 0),
                    )
                }),
            );
        }),
        IntSize::new(1000, 800),
    );
    // The list measured 0 to 360: its left and top the fixed margins', its bottom the ruler's; its content padded.
    assert_eq!(bounds(&rule, "liste"), Rect::new(16.0, 20.0, 360.0, 700.0));
    assert_eq!(bounds(&rule, "içerik"), Rect::new(24.0, 28.0, 352.0, 692.0));
    assert_eq!(bounds(&rule, "ayrıntı"), Rect::new(384.0, 0.0, 1000.0, 800.0));
}

/// Two panes, the detail's content focusable; the directive's `should_auto_focus_current_destination` as given.
#[kompozable]
fn FocusingScaffold(nav: Slot<Navigator>, scope_out: Slot<CoroutineScope>, auto_focus: bool) {
    *scope_out.borrow_mut() = Some(remember_coroutine_scope());
    let mut directive = calculate_pane_scaffold_directive(&current_window_adaptive_info_v2());
    directive.should_auto_focus_current_destination = auto_focus;
    let n: Navigator = remember_list_detail_pane_scaffold_navigator(scaffold_directive = directive);
    *nav.borrow_mut() = Some(n.clone());
    NavigableListDetailPaneScaffold(
        n,
        list_pane = |pane: &ThreePaneScaffoldPaneScope| {
            pane.AnimatedPane(content = |_: &AnimatedPaneScope| {});
        },
        detail_pane = |pane: &ThreePaneScaffoldPaneScope| {
            pane.AnimatedPane(
                content = |_: &AnimatedPaneScope| {
                    Box(modifier = Modifier.size(40.dp()).focusable().test_tag("odak"));
                },
            );
        },
    );
}

/// The current destination's pane takes the focus when it changes (into its first focusable; a change of the
/// scaffold's value — its equality leaves the destination out — so one pane at a time here) — unless the directive
/// says not to (1.4's `shouldAutoFocusCurrentDestination`, `true` by default; not part of the directive's
/// equality, and `copy` sets it again).
fn the_focus_follows_the_destination_unless_the_directive_says_not() {
    for auto_focus in [true, false] {
        let (nav, scope): (Slot<Navigator>, Slot<CoroutineScope>) = (slot(), slot());
        let (n, s) = (nav.clone(), scope.clone());
        let rule = KompozTestRule::with_viewport(
            kompozable_lambda!(move || FocusingScaffold(n.clone(), s.clone(), auto_focus)),
            IntSize::new(400, 800),
        );
        assert!(!rule.on_node_with_tag("odak").exists());
        launch(&scope, get(&nav).navigate_to_with(ListDetailPaneScaffoldRole::Detail, Some(1)));
        finish_animations(&rule);
        if auto_focus {
            rule.on_node_with_tag("odak").assert_is_focused();
        } else {
            rule.on_node_with_tag("odak").assert_is_not_focused();
        }
    }
    let default = PaneScaffoldDirective::Default();
    assert!(default.should_auto_focus_current_destination);
    let mut off = default.clone();
    off.should_auto_focus_current_destination = false;
    assert_eq!(off, default);
    assert!(named_args!(off.copy(max_horizontal_partitions = 1)).should_auto_focus_current_destination);
}

/// 1.4: a navigator given a new directive snaps its scaffold's state to the new value at once (before, the value
/// changed but the state stayed until the next navigation).
fn a_navigator_snaps_to_a_new_directive() {
    let partitions = mutable_state_of(2);
    let nav: Slot<Navigator> = slot();
    let (p, n) = (partitions.clone(), nav.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let directive = named_args!(PaneScaffoldDirective::Default().copy(max_horizontal_partitions = p.get()));
            let navigator: Navigator = remember_list_detail_pane_scaffold_navigator(scaffold_directive = directive);
            *n.borrow_mut() = Some(navigator.clone());
            NavigableListDetailPaneScaffold(
                navigator,
                list_pane = |pane: &ThreePaneScaffoldPaneScope| {
                    pane.AnimatedPane(modifier = Modifier.test_tag("liste"), content = |_: &AnimatedPaneScope| {});
                },
                detail_pane = |pane: &ThreePaneScaffoldPaneScope| {
                    pane.AnimatedPane(modifier = Modifier.test_tag("ayrıntı"), content = |_: &AnimatedPaneScope| {});
                },
            );
        }),
        IntSize::new(1000, 800),
    );
    let navigator = get(&nav);
    assert!(rule.on_node_with_tag("liste").exists() && rule.on_node_with_tag("ayrıntı").exists());
    // One partition: the list alone (the destination), the state snapped there — no motion on the way.
    rule.main_clock().set_auto_advance(false);
    partitions.set(1);
    rule.advance_frame();
    rule.advance_frame();
    let state = navigator.scaffold_state();
    assert_eq!(state.target_state(), navigator.scaffold_value());
    assert_eq!(state.current_state(), navigator.scaffold_value());
    assert_eq!(navigator.scaffold_value().primary, PaneAdaptedValue::Hidden);
    finish_animations(&rule);
    assert!(rule.on_node_with_tag("liste").exists() && !rule.on_node_with_tag("ayrıntı").exists());
}
