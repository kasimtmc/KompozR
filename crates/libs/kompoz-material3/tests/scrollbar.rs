//! Material's visual-only scrollbar as Compose's material3 (1.6.0-alpha01) has it (Scrollbar.kt, new in 1.6):
//! the thumb by the scroll indicator state (its length the viewport's share, at least its least length and at most
//! its fraction of the track, its place by the offset), at the end edge of a vertical scroller (by the layout
//! direction) or the bottom of a horizontal one, a track where given, nothing where the content fits or the track
//! is too short; shown as the content scrolls and faded out after its delay (or always shown); its defaults; the
//! same scrollbar kept while it is composed again of the same scrollable; and 1.6's ScrollbarSamples.kt (2).
//! Density 1: dp are px; the viewport is 400 × 800.

#![allow(non_snake_case, non_upper_case_globals)]

#[path = "../../../core/kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_coroutines::{CoroutineScope, remember_coroutine_scope};
use kompoz_foundation::gestures::{Orientation, ScrollIndicatorState};
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_material3::prelude::*;
use kompoz_material3::{NonInteractiveScrollbarDefaults, NonInteractiveScrollbarModifiers};
use kompoz_runtime::*;
use kompoz_test::{KompozTestRule, RecordingCanvas};
use kompoz_ui::platform::LocalLayoutDirection;
use kompoz_ui::{Alignment, Modifier};
use std::cell::RefCell;
use std::rc::Rc;

tests!(
    the_thumb_shows_the_viewport_s_share_where_the_content_is_scrolled_to,
    a_horizontal_scrollbar_is_at_the_bottom_and_mirrors_right_to_left,
    no_scrollbar_where_the_content_fits_or_the_track_is_too_short,
    the_scrollbar_shows_as_the_content_scrolls_and_fades_out_after,
    composed_again_of_the_same_scrollable_the_scrollbar_stays,
    scrollbar_defaults_and_their_checks,
    // 1.6's ScrollbarSamples.kt
    non_interactive_scrollbar_with_lazy_column_sample,
    non_interactive_scrollbar_with_vertical_scroll_sample,
);

type Slot<T> = Rc<RefCell<Option<T>>>;

fn slot<T>() -> Slot<T> {
    Rc::new(RefCell::new(None))
}

fn get<T: Clone>(s: &Slot<T>) -> T {
    s.borrow().clone().expect("set by the composition")
}

fn near(a: f32, b: f32, by: f32) -> bool {
    (a - b).abs() <= by
}

fn launch(scope: &Slot<CoroutineScope>, f: impl std::future::Future<Output = ()> + 'static) {
    get(scope).launch(f);
}

/// The rects drawn in `color` and their corner radius, in order.
fn rects_of(canvas: &RecordingCanvas, color: Color) -> Vec<(Rect, f32)> {
    canvas
        .rects
        .iter()
        .zip(canvas.rect_colors.iter().zip(&canvas.rect_radii))
        .filter(|(_, (c, _))| **c == color)
        .map(|(r, (_, radius))| (*r, *radius))
        .collect()
}

/// The theme's thumb color (the outline at 70%).
fn thumb() -> Color {
    named_args!(light_color_scheme().outline.copy(alpha = 0.7))
}

/// A lazy column of `count` 50 dp rows over the window with a scrollbar of its state (`fade` its fade, a red track
/// where `track`), right to left where `rtl` says.
fn list_rule(
    count: i32,
    fade: bool,
    track: bool,
    rtl: MutableState<bool>,
    list: Slot<LazyListState>,
    scope: Slot<CoroutineScope>,
) -> KompozTestRule {
    KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let state = remember_lazy_list_state();
            *list.borrow_mut() = Some(state.clone());
            *scope.borrow_mut() = Some(remember_coroutine_scope());
            let direction = if rtl.get() { LayoutDirection::Rtl } else { LayoutDirection::Ltr };
            KompozitionLocalProvider(&[LocalLayoutDirection.provides(direction)], move || {
                let indicator = state.scroll_indicator_state().expect("a lazy list's");
                let scrollbar = named_args!(Modifier.fill_max_size().non_interactive_scrollbar(
                    indicator,
                    Orientation::Vertical,
                    track_color = if track { Color::Red } else { Color::Transparent },
                    is_fade_enabled = fade,
                ));
                LazyColumn(
                    state = Some(state.clone()),
                    modifier = scrollbar,
                    content = move |scope: &mut LazyListScope| {
                        scope.items(count, |_| {
                            kompozable_block!(Box(modifier = Modifier.fill_max_width().height(50.dp())))
                        });
                    },
                );
            });
        }),
        IntSize::new(400, 800),
    )
}

fn the_thumb_shows_the_viewport_s_share_where_the_content_is_scrolled_to() {
    let (list, scope) = (slot(), slot());
    let rtl = mutable_state_of(false);
    let rule = list_rule(100, false, true, rtl.clone(), list.clone(), scope.clone());
    rule.wait_for_idle();
    // 5000 of content in 800: the track 796 long (2 dp in at both ends), the thumb 800/5000 of it (127.36), 4 dp wide
    // at the end edge, round ends (2 dp); the track the whole 796, square.
    let canvas = rule.draw();
    let thumbs = rects_of(&canvas, thumb());
    assert_eq!(thumbs.len(), 1, "{:?}", canvas.rect_colors);
    let (t, radius) = thumbs[0];
    assert!(near(t.left, 396.0, 0.01) && near(t.width(), 4.0, 0.01) && near(t.top, 2.0, 0.01), "{t:?}");
    assert!(near(t.height(), 796.0 * 800.0 / 5000.0, 0.01) && near(radius, 2.0, 0.01), "{t:?} {radius}");
    let tracks = rects_of(&canvas, Color::Red);
    assert!(tracks.len() == 1 && near(tracks[0].0.height(), 796.0, 0.01) && tracks[0].1 == 0.0, "{tracks:?}");
    // Scrolled 1050 of its 4200: a quarter of the way down the track's free length.
    launch(&scope, named_args!(get(&list).scroll_to_item(21)));
    rule.wait_for_idle();
    let (t, _) = rects_of(&rule.draw(), thumb())[0];
    let length = 796.0 * 800.0 / 5000.0;
    assert!(near(t.top, 2.0 + 0.25 * (796.0 - length), 0.5), "{t:?}");
    // Right to left: at the start edge (the left).
    rtl.set(true);
    rule.wait_for_idle();
    let (t, _) = rects_of(&rule.draw(), thumb())[0];
    assert!(near(t.left, 0.0, 0.01), "{t:?}");
    // A long content: the thumb no shorter than its 24 dp.
    let (list, scope) = (slot(), slot());
    let long = list_rule(100_000, false, false, mutable_state_of(false), list, scope);
    long.wait_for_idle();
    let (t, _) = rects_of(&long.draw(), thumb())[0];
    assert!(near(t.height(), 24.0, 0.01), "{t:?}");
}

fn a_horizontal_scrollbar_is_at_the_bottom_and_mirrors_right_to_left() {
    let (rtl, scroll): (MutableState<bool>, Slot<ScrollState>) = (mutable_state_of(false), slot());
    let (r, sc) = (rtl.clone(), scroll.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let state = remember_scroll_state();
            *sc.borrow_mut() = Some(state.clone());
            let direction = if r.get() { LayoutDirection::Rtl } else { LayoutDirection::Ltr };
            KompozitionLocalProvider(&[LocalLayoutDirection.provides(direction)], move || {
                let indicator: Rc<dyn ScrollIndicatorState> = state.scroll_indicator_state().unwrap();
                Row(
                    modifier = named_args!(Modifier.size_wh(400.dp(), 100.dp()).non_interactive_scrollbar(
                        indicator,
                        Orientation::Horizontal,
                        is_fade_enabled = false,
                        cross_axis_track_inset = 6.dp(),
                    ))
                    .horizontal_scroll(&state),
                    content = || Box(modifier = Modifier.size_wh(1600.dp(), 100.dp())),
                );
            });
        }),
        IntSize::new(400, 800),
    );
    rule.wait_for_idle();
    // At the bottom, 6 dp up; 396 of track, the thumb a quarter of it (99), from the start's 2 dp.
    let (t, _) = rects_of(&rule.draw(), thumb())[0];
    assert!(near(t.bottom, 100.0 - 6.0, 0.01) && near(t.height(), 4.0, 0.01), "{t:?}");
    assert!(near(t.width(), 99.0, 0.01) && near(t.left, 2.0, 0.01), "{t:?}");
    // Scrolled to its end: at the track's end; right to left, mirrored (at its start, the left).
    get(&scroll).dispatch_raw_delta(1200.0);
    rule.wait_for_idle();
    let (t, _) = rects_of(&rule.draw(), thumb())[0];
    assert!(near(t.right, 398.0, 0.01), "{t:?}");
    rtl.set(true);
    rule.wait_for_idle();
    let (t, _) = rects_of(&rule.draw(), thumb())[0];
    // (a reversed scroll state's indicator offset counts from its end: right to left the scroll's start is at the
    // right, where the content shows its start)
    let offset = get(&scroll).scroll_indicator_state().unwrap().scroll_offset() as f32;
    let expected_right = 398.0 - offset / 1200.0 * (396.0 - 99.0);
    assert!(near(t.right, expected_right, 0.5), "{t:?} {offset}");
}

fn no_scrollbar_where_the_content_fits_or_the_track_is_too_short() {
    let (list, scope) = (slot(), slot());
    let fits = list_rule(10, false, true, mutable_state_of(false), list, scope);
    fits.wait_for_idle();
    let canvas = fits.draw();
    assert!(rects_of(&canvas, thumb()).is_empty() && rects_of(&canvas, Color::Red).is_empty());
    // A track of 16 (20 − 2 × 2) can't hold a 24 dp thumb.
    let rule = KompozTestRule::new(kompozable_lambda!(|| {
        let state = remember_scroll_state();
        Column(
            modifier = named_args!(Modifier.size_wh(100.dp(), 20.dp()).non_interactive_scrollbar(
                state.scroll_indicator_state().unwrap(),
                Orientation::Vertical,
                is_fade_enabled = false,
            ))
            .vertical_scroll(&state),
            content = || Box(modifier = Modifier.size_wh(100.dp(), 200.dp())),
        );
    }));
    rule.wait_for_idle();
    assert!(rects_of(&rule.draw(), thumb()).is_empty());
}

fn the_scrollbar_shows_as_the_content_scrolls_and_fades_out_after() {
    let (list, scope) = (slot(), slot());
    let rule = list_rule(100, true, false, mutable_state_of(false), list.clone(), scope.clone());
    rule.wait_for_idle();
    // Not scrolled yet: hidden.
    assert!(rects_of(&rule.draw(), thumb()).is_empty());
    rule.main_clock().set_auto_advance(false);
    get(&list).dispatch_raw_delta(100.0);
    rule.advance_frame();
    rule.draw();
    rule.advance_frame();
    // Scrolled: shown at once, in full.
    assert_eq!(rects_of(&rule.draw(), thumb()).len(), 1);
    // Scrolled again within the 400 ms: still shown 300 ms after that.
    rule.advance_time_by(300);
    get(&list).dispatch_raw_delta(100.0);
    rule.advance_frame();
    rule.draw();
    rule.advance_time_by(300);
    assert_eq!(rects_of(&rule.draw(), thumb()).len(), 1, "kept by the second scroll");
    // Still for 400 ms: fading over 250 ms (part way: fainter), then gone.
    rule.advance_time_by(250);
    let canvas = rule.draw();
    let fading: Vec<Color> = canvas.rect_colors.iter().copied().filter(|c| c.red() == thumb().red()).collect();
    assert!(fading.iter().any(|c| c.alpha() < 0.7 && c.alpha() > 0.0), "{fading:?}");
    rule.advance_time_by(400);
    assert!(rules_thumbs_gone(&rule));
}

/// No thumb drawn (at any alpha).
fn rules_thumbs_gone(rule: &KompozTestRule) -> bool {
    !rule.draw().rect_colors.iter().any(|c| c.red() == thumb().red() && c.green() == thumb().green() && c.alpha() > 0.0)
}

fn composed_again_of_the_same_scrollable_the_scrollbar_stays() {
    // The element is equal for a new indicator handle of the same list (Compose's states hand one object out): the
    // node and its fade are kept as the composition runs again.
    let (list, scope) = (slot::<LazyListState>(), slot());
    let again = mutable_state_of(0);
    let (l, s, a) = (list.clone(), scope.clone(), again.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            a.get();
            let state = remember_lazy_list_state();
            *l.borrow_mut() = Some(state.clone());
            *s.borrow_mut() = Some(remember_coroutine_scope());
            LazyColumn(
                state = Some(state.clone()),
                modifier = Modifier
                    .fill_max_size()
                    .non_interactive_scrollbar(state.scroll_indicator_state().unwrap(), Orientation::Vertical),
                content = |scope: &mut LazyListScope| {
                    scope.items(100, |_| kompozable_block!(Box(modifier = Modifier.fill_max_width().height(50.dp()))));
                },
            );
        }),
        IntSize::new(400, 800),
    );
    rule.wait_for_idle();
    let (first, second) = (get(&list).scroll_indicator_state().unwrap(), get(&list).scroll_indicator_state().unwrap());
    assert!(*first == *second, "the same list's");
    let other = LazyListState::new(0, 0);
    assert!(*first != *other.scroll_indicator_state().unwrap(), "another list's");
    rule.main_clock().set_auto_advance(false);
    get(&list).dispatch_raw_delta(100.0);
    rule.advance_frame();
    rule.draw();
    rule.advance_frame();
    assert_eq!(rects_of(&rule.draw(), thumb()).len(), 1);
    again.set(1);
    rule.advance_frame();
    rule.advance_frame();
    assert_eq!(rects_of(&rule.draw(), thumb()).len(), 1, "still shown");
}

fn scrollbar_defaults_and_their_checks() {
    assert_eq!(NonInteractiveScrollbarDefaults::ThumbOpacity, 0.7);
    assert_eq!(NonInteractiveScrollbarDefaults::ThumbFadeDurationMillis, 250);
    assert_eq!(NonInteractiveScrollbarDefaults::ThumbFadeDelayMillis, 400);
    assert_eq!(NonInteractiveScrollbarDefaults::Thickness, Dp(4.0));
    assert_eq!(NonInteractiveScrollbarDefaults::ThumbMinLength, Dp(24.0));
    assert_eq!(NonInteractiveScrollbarDefaults::ThumbMaxLengthFraction, 0.9);
    assert_eq!(NonInteractiveScrollbarDefaults::MainAxisTrackInset, Dp(2.0));
    assert_eq!(NonInteractiveScrollbarDefaults::CrossAxisTrackInset, Dp(0.0));
    let seen = slot();
    let s = seen.clone();
    let _rule = KompozTestRule::new(kompozable_lambda!(move || {
        *s.borrow_mut() = Some(NonInteractiveScrollbarDefaults.thumb_color());
    }));
    assert_eq!(get(&seen), thumb());
    // A most fraction outside 0..1: Compose's IllegalArgumentException.
    let state = ScrollState::new(0);
    let refused = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        named_args!(Modifier.non_interactive_scrollbar(
            state.scroll_indicator_state().unwrap(),
            Orientation::Vertical,
            thumb_color = Color::Black,
            thumb_max_length_fraction = 1.5,
        ))
    }));
    assert!(refused.is_err());
}

// ---- 1.6's ScrollbarSamples.kt -----------------------------------------------------------------------------------

#[kompozable]
fn NonInteractiveScrollbarWithLazyColumnSample() {
    let state = remember_lazy_list_state();
    let scroll_indicator_state = state.scroll_indicator_state();
    let scrollbar_modifier = if let Some(scroll_indicator_state) = scroll_indicator_state {
        named_args!(Modifier.non_interactive_scrollbar(scroll_indicator_state, orientation = Orientation::Vertical))
    } else {
        Modifier
    };

    LazyColumn(
        state = Some(state),
        modifier = Modifier.fill_max_size().then(scrollbar_modifier),
        content = |scope: &mut LazyListScope| {
            scope.items(100, |index| {
                kompozable_block!({
                    Text(
                        text = format!("Item {index}"),
                        modifier = Modifier.fill_max_width().height(50.dp()).wrap_content_size(Alignment::Center),
                    )
                })
            });
        },
    );
}

#[kompozable]
fn NonInteractiveScrollbarWithVerticalScrollSample() {
    let state = remember_scroll_state();
    let scroll_indicator_state = state.scroll_indicator_state();
    let scrollbar_modifier = if let Some(scroll_indicator_state) = scroll_indicator_state {
        named_args!(Modifier.non_interactive_scrollbar(scroll_indicator_state, orientation = Orientation::Vertical))
    } else {
        Modifier
    };

    Column(
        modifier = Modifier
            .fill_max_size()
            // Chain before verticalScroll so the scrollbar doesn't scroll with content.
            .then(scrollbar_modifier)
            .vertical_scroll(&state),
        content = || {
            for index in 0..100 {
                Text(
                    text = format!("Item {index}"),
                    modifier = Modifier.fill_max_width().height(50.dp()).wrap_content_size(Alignment::Center),
                );
            }
        },
    );
}

/// Scrolls the window's content up by `by` (a slow drag in its middle).
fn drag_up(rule: &KompozTestRule, by: f32) {
    let host = rule.host();
    host.pointer_down(Offset::new(200.0, 600.0), -1, 0, kompoz_ui::input::PointerType::Touch);
    for i in 1..=20 {
        rule.advance_frame();
        host.pointer_move(Offset::new(200.0, 600.0 - by * i as f32 / 20.0), -1, 0);
    }
    host.pointer_up(Offset::new(200.0, 600.0 - by), -1, 0);
}

fn non_interactive_scrollbar_with_lazy_column_sample() {
    let rule = KompozTestRule::with_viewport(NonInteractiveScrollbarWithLazyColumnSample, IntSize::new(400, 800));
    rule.wait_for_idle();
    rule.on_node_with_text("Item 0").assert_exists();
    assert!(rects_of(&rule.draw(), thumb()).is_empty(), "hidden until it scrolls");
    rule.main_clock().set_auto_advance(false);
    drag_up(&rule, 300.0);
    rule.advance_frame();
    let thumbs = rects_of(&rule.draw(), thumb());
    assert!(thumbs.len() == 1 && near(thumbs[0].0.left, 396.0, 0.01) && thumbs[0].0.top > 2.0, "{thumbs:?}");
}

fn non_interactive_scrollbar_with_vertical_scroll_sample() {
    let rule = KompozTestRule::with_viewport(NonInteractiveScrollbarWithVerticalScrollSample, IntSize::new(400, 800));
    rule.wait_for_idle();
    rule.main_clock().set_auto_advance(false);
    drag_up(&rule, 300.0);
    rule.advance_frame();
    // (before the scroll in the chain: the scrollbar stays in the window as the column scrolls)
    let thumbs = rects_of(&rule.draw(), thumb());
    assert!(thumbs.len() == 1 && near(thumbs[0].0.left, 396.0, 0.01), "{thumbs:?}");
    let t = thumbs[0].0;
    assert!(t.top >= 2.0 && t.bottom <= 798.0, "{t:?}");
}
