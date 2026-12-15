//! KompozR's desktop scrolling: how a mouse scrolls what scrolls (`DesktopScrollType`, `LocalDesktopScrollConfig`,
//! `Modifier.desktop_scroll_type`) — a horizontal scrollable by a mouse's drag (past the touch slop, with its fling)
//! and the wheel (a vertical turn too where nothing around scrolls vertically), a vertical one by the wheel only
//! unless asked; a click inside still clicking, a text's selection keeping its drags, the nested vertical page
//! keeping the wheel. Numbers in px (density 1).

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use common::*;
use kompoz_foundation::lazy::LazyListState;
use kompoz_foundation::pager::{HorizontalPager, remember_pager_state};
use kompoz_foundation::prelude::*;
use kompoz_foundation::text::selection::SelectionContainer;
use kompoz_graphics::*;
use kompoz_runtime::*;
use kompoz_test::*;
use kompoz_ui::input::*;
use kompoz_ui::platform::{LocalLayoutDirection, PlatformCallbacks, ViewConfiguration};
use kompoz_ui::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

tests!(
    a_mouse_drag_scrolls_a_lazy_row_and_flings,
    a_mouse_drag_scrolls_a_horizontal_scroll_and_a_pager,
    a_vertical_list_takes_a_mouse_drag_only_when_asked,
    a_component_or_the_app_chooses_the_wheel_or_the_drag,
    a_click_inside_still_clicks_and_a_drag_does_not,
    a_vertical_wheel_scrolls_a_row_only_where_nothing_scrolls_vertically,
    a_vertical_wheel_follows_the_reading_direction,
    a_text_selection_keeps_its_mouse_drags,
    a_drag_and_drop_source_keeps_its_mouse_drags,
    a_mouse_drag_on_a_row_is_the_rows_not_a_draggable_around_it,
    a_wheel_brings_back_an_app_bar_the_page_fits_without,
    a_vertical_wheel_is_a_vertical_pages_in_a_horizontal_pager,
    a_row_scrolling_by_a_vertical_turn_leaves_the_next_to_a_vertical_card,
);

fn at(x: f32, y: f32) -> Offset {
    Offset::new(x, y)
}

/// A mouse pressed at `from`, moved over `frames` frames to `to`, let go at once (a fling at its speed).
fn mouse_swipe(rule: &KompozTestRule, from: Offset, to: Offset, frames: i32) {
    let h = rule.host();
    h.pointer_down(from, -1, 0, PointerType::Mouse);
    for i in 1..=frames {
        rule.advance_frame();
        h.pointer_move(from + (to - from) * (i as f32 / frames as f32), -1, 0);
    }
    h.pointer_up(to, -1, 0);
    rule.advance_frame();
}

/// The same, held 200 ms before letting go (no fling).
fn mouse_drag(rule: &KompozTestRule, from: Offset, to: Offset, frames: i32) {
    let h = rule.host();
    h.pointer_move(from, -1, 0);
    h.pointer_down(from, -1, 0, PointerType::Mouse);
    for i in 1..=frames {
        rule.advance_frame();
        h.pointer_move(from + (to - from) * (i as f32 / frames as f32), -1, 0);
    }
    rule.advance_time_by(200);
    h.pointer_up(to, -1, 0);
    rule.wait_for_idle();
}

/// A mouse moved as a real one is: pressed at `from`, a pixel at a time along the way to `to` (a step on both axes
/// where the way slants), `per_frame` moves between two frames, held there, let go.
fn mouse_drag_by_pixels(rule: &KompozTestRule, from: Offset, to: Offset, per_frame: i32) {
    let h = rule.host();
    h.pointer_move(from, -1, 0);
    h.pointer_down(from, -1, 0, PointerType::Mouse);
    let steps = (to.x - from.x).abs().max((to.y - from.y).abs()).round() as i32;
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let p = from + (to - from) * t;
        h.pointer_move(Offset::new(p.x.round(), p.y.round()), -1, 0);
        if i % per_frame == 0 {
            rule.advance_frame();
        }
    }
    rule.advance_time_by(200);
    h.pointer_up(to, -1, 0);
    rule.wait_for_idle();
}

/// A wheel's notches at `p` (down positive), settled.
fn wheel(rule: &KompozTestRule, p: Offset, notches: Offset) {
    rule.host().scroll(p, notches);
    rule.wait_for_idle();
}

/// A 400 × 400 window: a LazyRow of 20 boxes 100 wide, 100 tall, of `modifier`, telling its clicks.
fn row_rule(state: LazyListState, modifier: Modifier, clicks: Rc<Cell<i32>>) -> KompozTestRule {
    KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let clicks = clicks.clone();
            LazyRow(
                modifier = modifier.clone().fill_max_width().height(100.dp()).test_tag("row"),
                state = Some(state.clone()),
                content = move |this: &mut LazyListScope| {
                    let clicks = clicks.clone();
                    this.items(20, move |i| {
                        let clicks = clicks.clone();
                        Box(modifier = Modifier
                            .size(100.dp())
                            .clickable(move || clicks.set(clicks.get() + 1))
                            .test_tag(format!("box{i}")));
                    });
                },
            );
        }),
        IntSize::new(400, 400),
    )
}

/// How far a LazyRow of 100 px items is scrolled.
fn scrolled(state: &LazyListState) -> i32 {
    state.first_visible_item_index() * 100 + state.first_visible_item_scroll_offset()
}

fn a_mouse_drag_scrolls_a_lazy_row_and_flings() {
    let state = LazyListState::new(0, 0);
    let rule = row_rule(state.clone(), Modifier, Rc::new(Cell::new(0)));
    // Held still before letting go: as far as the mouse went past the touch slop (the content with it).
    mouse_drag(&rule, at(300.0, 50.0), at(100.0, 50.0), 20);
    let slow = scrolled(&state);
    assert!((190..=200).contains(&slow), "{slow}");
    // Back to the right: back to the start.
    mouse_drag(&rule, at(100.0, 50.0), at(390.0, 50.0), 20);
    assert_eq!(scrolled(&state), 0);
    // Let go moving: it flings on past where the mouse left it.
    mouse_swipe(&rule, at(300.0, 50.0), at(150.0, 50.0), 3);
    rule.wait_for_idle();
    let flung = scrolled(&state);
    assert!(flung > 300, "{flung}");
    // Up and down, nothing (a horizontal one).
    let before = scrolled(&state);
    mouse_drag(&rule, at(200.0, 10.0), at(200.0, 90.0), 10);
    assert_eq!(scrolled(&state), before);
}

fn a_mouse_drag_scrolls_a_horizontal_scroll_and_a_pager() {
    let scroll = ScrollState::new(0);
    let pager_page = Rc::new(Cell::new(0));
    let (s, page) = (scroll.clone(), pager_page.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let (s, page) = (s.clone(), page.clone());
            Column(
                content = move || {
                    let s = s.clone();
                    Row(
                        modifier = Modifier.fill_max_width().height(100.dp()).horizontal_scroll(&s),
                        content = || {
                            for _ in 0..10 {
                                Box(modifier = Modifier.size(100.dp()));
                            }
                        },
                    );
                    let state = remember_pager_state(page_count = || 5);
                    page.set(state.current_page());
                    HorizontalPager(
                        state = state.clone(),
                        modifier = Modifier.fill_max_width().height(100.dp()),
                        page_content = |p| Text(format!("Sayfa {p}")),
                    );
                },
            );
        }),
        IntSize::new(400, 400),
    );
    mouse_drag(&rule, at(300.0, 50.0), at(100.0, 50.0), 20);
    assert!((150..=200).contains(&scroll.value()), "{}", scroll.value());
    // The pager: a mouse's flick turns the page, as a finger's does.
    mouse_swipe(&rule, at(300.0, 150.0), at(200.0, 150.0), 3);
    rule.wait_for_idle();
    assert_eq!(pager_page.get(), 1);
    // The wheel too: a notch down, the next page (Compose's snapping fling of the wheel).
    wheel(&rule, at(200.0, 150.0), at(1.0, 0.0));
    assert_eq!(pager_page.get(), 2);
}

/// A 400 × 400 window: a LazyColumn of 50 rows 50 tall, `config` provided (none: the default).
fn column_rule(list: LazyListState, config: Option<DesktopScrollConfig>) -> KompozTestRule {
    KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let list = list.clone();
            let column = move || {
                LazyColumn(
                    modifier = Modifier.fill_max_size(),
                    state = Some(list.clone()),
                    content = |this: &mut LazyListScope| {
                        this.items(50, |_| Box(modifier = Modifier.fill_max_width().height(50.dp())));
                    },
                );
            };
            match config {
                Some(c) => KompozitionLocalProvider(&[LocalDesktopScrollConfig.provides(c)], column),
                None => column(),
            }
        }),
        IntSize::new(400, 400),
    )
}

fn a_vertical_list_takes_a_mouse_drag_only_when_asked() {
    // By default (Compose for desktop's): the wheel, not a mouse's drag; a finger's drags as ever.
    let list = LazyListState::new(0, 0);
    let rule = column_rule(list.clone(), None);
    mouse_drag(&rule, at(200.0, 300.0), at(200.0, 100.0), 20);
    assert_eq!(list.first_visible_item_index(), 0);
    wheel(&rule, at(200.0, 200.0), at(0.0, 1.0));
    assert_eq!(list.first_visible_item_scroll_offset() + list.first_visible_item_index() * 50, 64);
    // Asked for by the app's configuration: a mouse's drag too.
    let list = LazyListState::new(0, 0);
    let config = named_args!(DesktopScrollConfig(vertical = DesktopScrollType::WheelAndSwipe));
    let rule = column_rule(list.clone(), Some(config));
    mouse_drag(&rule, at(200.0, 300.0), at(200.0, 100.0), 20);
    let dragged = list.first_visible_item_index() * 50 + list.first_visible_item_scroll_offset();
    assert!((150..=200).contains(&dragged), "{dragged}");
}

fn a_component_or_the_app_chooses_the_wheel_or_the_drag() {
    // The wheel only on the row itself: a mouse's drag leaves it; Shift and the wheel (a horizontal turn) scroll it.
    let state = LazyListState::new(0, 0);
    let rule = row_rule(state.clone(), Modifier.desktop_scroll_type(DesktopScrollType::Wheel), Rc::new(Cell::new(0)));
    mouse_drag(&rule, at(300.0, 50.0), at(100.0, 50.0), 20);
    assert_eq!(scrolled(&state), 0);
    wheel(&rule, at(200.0, 50.0), at(1.0, 0.0));
    assert_eq!(scrolled(&state), 64);
    // The drag only, for the horizontal ones (along that way only): the wheel leaves it, a drag scrolls it.
    let state = LazyListState::new(0, 0);
    let rule = row_rule(
        state.clone(),
        named_args!(
            Modifier.desktop_scroll_type(DesktopScrollType::Swipe, orientation = Some(Orientation::Horizontal))
        ),
        Rc::new(Cell::new(0)),
    );
    wheel(&rule, at(200.0, 50.0), at(1.0, 0.0));
    wheel(&rule, at(200.0, 50.0), at(0.0, 1.0));
    assert_eq!(scrolled(&state), 0);
    mouse_drag(&rule, at(300.0, 50.0), at(100.0, 50.0), 20);
    assert!(scrolled(&state) > 100);
    // A vertical-only modifier doesn't touch a horizontal row: the default (both) stays.
    let state = LazyListState::new(0, 0);
    let rule = row_rule(
        state.clone(),
        named_args!(Modifier.desktop_scroll_type(DesktopScrollType::Wheel, orientation = Some(Orientation::Vertical))),
        Rc::new(Cell::new(0)),
    );
    mouse_drag(&rule, at(300.0, 50.0), at(100.0, 50.0), 20);
    assert!(scrolled(&state) > 100);
    // The app's: the nearest modifier over the local.
    let (state, other) = (LazyListState::new(0, 0), LazyListState::new(0, 0));
    let (s, o) = (state.clone(), other.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let (s, o) = (s.clone(), o.clone());
            let config = DesktopScrollConfig(horizontal = DesktopScrollType::Wheel);
            KompozitionLocalProvider(&[LocalDesktopScrollConfig.provides(config)], move || {
                let (s, o) = (s.clone(), o.clone());
                Column(
                    content = move || {
                        LazyRow(
                            modifier = Modifier.fill_max_width().height(100.dp()),
                            state = Some(s.clone()),
                            content = |this: &mut LazyListScope| {
                                this.items(20, |_| Box(modifier = Modifier.size(100.dp())));
                            },
                        );
                        LazyRow(
                            modifier = Modifier
                                .desktop_scroll_type(DesktopScrollType::WheelAndSwipe)
                                .fill_max_width()
                                .height(100.dp()),
                            state = Some(o.clone()),
                            content = |this: &mut LazyListScope| {
                                this.items(20, |_| Box(modifier = Modifier.size(100.dp())));
                            },
                        );
                    },
                );
            });
        }),
        IntSize::new(400, 400),
    );
    mouse_drag(&rule, at(300.0, 50.0), at(100.0, 50.0), 20);
    assert_eq!(scrolled(&state), 0);
    mouse_drag(&rule, at(300.0, 150.0), at(100.0, 150.0), 20);
    assert!(scrolled(&other) > 190, "{}", scrolled(&other));
}

fn a_click_inside_still_clicks_and_a_drag_does_not() {
    let state = LazyListState::new(0, 0);
    let clicks = Rc::new(Cell::new(0));
    let rule = row_rule(state.clone(), Modifier, clicks.clone());
    // A click: clicked, not scrolled.
    let h = rule.host();
    h.pointer_down(at(150.0, 50.0), -1, 0, PointerType::Mouse);
    rule.advance_frame();
    h.pointer_up(at(150.0, 50.0), -1, 0);
    rule.wait_for_idle();
    assert_eq!((clicks.get(), scrolled(&state)), (1, 0));
    // A click with a little move (short of the touch slop, past a mouse's own): still a click.
    h.pointer_down(at(150.0, 50.0), -1, 0, PointerType::Mouse);
    rule.advance_frame();
    h.pointer_move(at(146.0, 51.0), -1, 0);
    rule.advance_frame();
    h.pointer_up(at(146.0, 51.0), -1, 0);
    rule.wait_for_idle();
    assert_eq!((clicks.get(), scrolled(&state)), (2, 0));
    // A drag: scrolled, the click cancelled.
    mouse_drag(&rule, at(350.0, 50.0), at(150.0, 50.0), 20);
    assert!(clicks.get() == 2 && scrolled(&state) > 100, "{} {}", clicks.get(), scrolled(&state));
    // Not the primary button: neither.
    let before = scrolled(&state);
    h.mouse_button(at(300.0, 50.0), -1, PointerButton::Secondary, true);
    for i in 1..=10 {
        rule.advance_frame();
        h.pointer_move(at(300.0 - 20.0 * i as f32, 50.0), -1, 0);
    }
    h.mouse_button(at(100.0, 50.0), -1, PointerButton::Secondary, false);
    rule.wait_for_idle();
    assert_eq!(scrolled(&state), before);
}

fn a_vertical_wheel_scrolls_a_row_only_where_nothing_scrolls_vertically() {
    // Alone: a turn down moves it on (the content to the left), a notch's 64.
    let state = LazyListState::new(0, 0);
    let rule = row_rule(state.clone(), Modifier, Rc::new(Cell::new(0)));
    wheel(&rule, at(200.0, 50.0), at(0.0, 1.0));
    assert_eq!(scrolled(&state), 64);
    wheel(&rule, at(200.0, 50.0), at(0.0, -1.0));
    assert_eq!(scrolled(&state), 0);
    // In a page that scrolls vertically: the page takes it (at its end too), Shift's horizontal turn the row.
    let (row, page) = (LazyListState::new(0, 0), ScrollState::new(0));
    let (r, p) = (row.clone(), page.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let (r, p) = (r.clone(), p.clone());
            Column(
                modifier = Modifier.fill_max_size().vertical_scroll(&p),
                content = move || {
                    LazyRow(
                        modifier = Modifier.fill_max_width().height(100.dp()),
                        state = Some(r.clone()),
                        content = |this: &mut LazyListScope| {
                            this.items(20, |_| Box(modifier = Modifier.size(100.dp())));
                        },
                    );
                    Box(modifier = Modifier.fill_max_width().height(500.dp()));
                },
            );
        }),
        IntSize::new(400, 400),
    );
    wheel(&rule, at(200.0, 50.0), at(0.0, 1.0));
    assert_eq!((scrolled(&row), page.value()), (0, 64));
    wheel(&rule, at(200.0, 50.0), at(0.0, -1.0));
    assert_eq!((scrolled(&row), page.value()), (0, 0));
    // (at the page's top, up again: still the page's — it can scroll, the other way)
    wheel(&rule, at(200.0, 50.0), at(0.0, -1.0));
    assert_eq!((scrolled(&row), page.value()), (0, 0));
    wheel(&rule, at(200.0, 50.0), at(1.0, 0.0));
    assert_eq!((scrolled(&row), page.value()), (64, 0));
    // A page whose content fits doesn't scroll: the row takes a vertical turn.
    let (row, page) = (LazyListState::new(0, 0), ScrollState::new(0));
    let (r, p) = (row.clone(), page.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let (r, p) = (r.clone(), p.clone());
            Column(
                modifier = Modifier.fill_max_size().vertical_scroll(&p),
                content = move || {
                    LazyRow(
                        modifier = Modifier.fill_max_width().height(100.dp()),
                        state = Some(r.clone()),
                        content = |this: &mut LazyListScope| {
                            this.items(20, |_| Box(modifier = Modifier.size(100.dp())));
                        },
                    );
                },
            );
        }),
        IntSize::new(400, 400),
    );
    wheel(&rule, at(200.0, 50.0), at(0.0, 1.0));
    assert_eq!((scrolled(&row), page.value()), (64, 0));
    // The wheel only for the vertical ones (`Swipe` for the row): a vertical turn isn't the row's then either.
    let state = LazyListState::new(0, 0);
    let rule = row_rule(state.clone(), Modifier.desktop_scroll_type(DesktopScrollType::Swipe), Rc::new(Cell::new(0)));
    wheel(&rule, at(200.0, 50.0), at(0.0, 1.0));
    assert_eq!(scrolled(&state), 0);
}

fn a_vertical_wheel_follows_the_reading_direction() {
    // Right to left: a turn down moves the content to the right (on along the row, its start at the right).
    let state = LazyListState::new(0, 0);
    let s = state.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let s = s.clone();
            KompozitionLocalProvider(&[LocalLayoutDirection.provides(LayoutDirection::Rtl)], move || {
                LazyRow(
                    modifier = Modifier.fill_max_width().height(100.dp()),
                    state = Some(s.clone()),
                    content = |this: &mut LazyListScope| {
                        this.items(20, |_| Box(modifier = Modifier.size(100.dp())));
                    },
                );
            });
        }),
        IntSize::new(400, 400),
    );
    wheel(&rule, at(200.0, 50.0), at(0.0, 1.0));
    assert_eq!(scrolled(&state), 64);
    // A mouse's drag to the right too (the content follows the mouse).
    mouse_drag(&rule, at(100.0, 50.0), at(300.0, 50.0), 20);
    assert!(scrolled(&state) > 64 + 150, "{}", scrolled(&state));
}

/// A clipboard of the test's own.
#[derive(Default)]
struct Clipboard(RefCell<Option<String>>);

impl PlatformCallbacks for Clipboard {
    fn get_clip_entry(&self) -> Option<kompoz_ui::clipboard::ClipEntry> {
        self.0.borrow().clone().map(kompoz_ui::clipboard::ClipEntry::with_plain_text)
    }
    fn set_clip_entry(&self, entry: Option<kompoz_ui::clipboard::ClipEntry>) {
        *self.0.borrow_mut() = entry.and_then(|e| e.read_plain_text());
    }
}

fn a_text_selection_keeps_its_mouse_drags() {
    // A selectable text in a horizontally scrolling row: a mouse's drag across it selects, the row stays.
    let scroll = ScrollState::new(0);
    let s = scroll.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let s = s.clone();
            Row(
                modifier = Modifier.fill_max_width().height(100.dp()).horizontal_scroll(&s),
                content = || {
                    SelectionContainer(
                        content = || {
                            Text("bir iki üç dört beş altı yedi sekiz dokuz on on bir on iki on üç on dört on beş");
                        },
                    );
                },
            );
        }),
        IntSize::new(400, 400),
    );
    let clipboard = Rc::new(Clipboard::default());
    rule.host().set_callbacks(clipboard.clone());
    mouse_drag(&rule, at(300.0, 8.0), at(50.0, 8.0), 20);
    assert_eq!(scroll.value(), 0);
    // (selected: copied, something)
    rule.host().key_down(Key::C, shortcut_modifier());
    rule.host().key_up(Key::C, shortcut_modifier());
    rule.wait_for_idle();
    let copied = clipboard.0.borrow().clone().unwrap_or_default();
    assert!(copied.len() > 5, "{copied:?}");
}

/// A drop target counting the drags that start.
struct Starts(Rc<Cell<i32>>);

impl DragAndDropTarget for Starts {
    fn on_drop(&self, _: &DragAndDropEvent) -> bool {
        false
    }
    fn on_started(&self, _: &DragAndDropEvent) {
        self.0.set(self.0.get() + 1);
    }
}

fn a_drag_and_drop_source_keeps_its_mouse_drags() {
    // Drag-and-drop sources in a LazyRow: a mouse's drag takes the item out (a mouse's slop, before the row's), the
    // row stays; below them (no source there) the row scrolls.
    let state = LazyListState::new(0, 0);
    let starts = Rc::new(Cell::new(0));
    let (s, st) = (state.clone(), starts.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let (s, st) = (s.clone(), st.clone());
            Column(
                content = move || {
                    LazyRow(
                        modifier = Modifier.fill_max_width().height(100.dp()),
                        state = Some(s.clone()),
                        content = |this: &mut LazyListScope| {
                            this.items(20, |i| {
                                Box(
                                    modifier = Modifier.size(100.dp()),
                                    content = move || {
                                        Box(modifier =
                                            Modifier.size_wh(100.dp(), 50.dp()).drag_and_drop_source(move |_| {
                                                Some(DragAndDropTransferData {
                                                    clip_entry: kompoz_ui::clipboard::ClipEntry::with_plain_text(
                                                        format!("{i}"),
                                                    ),
                                                    ..Default::default()
                                                })
                                            }));
                                    },
                                );
                            });
                        },
                    );
                    let st = st.clone();
                    let target: Rc<dyn DragAndDropTarget> =
                        remember(move || Rc::new(Starts(st.clone())) as Rc<dyn DragAndDropTarget>);
                    Box(modifier = Modifier
                        .fill_max_width()
                        .height(200.dp())
                        .drag_and_drop_target(|_: &DragAndDropEvent| true, target));
                },
            );
        }),
        IntSize::new(400, 400),
    );
    let h = rule.host();
    h.pointer_move(at(300.0, 25.0), -1, 0); // (a mouse comes over it first: the source's detectors started)
    rule.wait_for_idle();
    h.pointer_down(at(300.0, 25.0), -1, 0, PointerType::Mouse);
    for i in 1..=10 {
        rule.advance_frame();
        h.pointer_move(at(300.0 - 20.0 * i as f32, 25.0), -1, 0);
    }
    assert_eq!(starts.get(), 1);
    h.key_down(Key::Escape, KeyModifiers::None);
    h.pointer_up(at(100.0, 25.0), -1, 0);
    rule.wait_for_idle();
    assert_eq!(scrolled(&state), 0);
    mouse_drag(&rule, at(300.0, 75.0), at(100.0, 75.0), 20);
    assert!(starts.get() == 1 && scrolled(&state) > 100, "{}", scrolled(&state));
}

/// A row of clickable boxes (a LazyRow) at the top of a 400 × 400 box that is `draggable` along `orientation` (a
/// drawer, a sheet, a pager around it), telling how far it was dragged.
fn row_in_draggable_rule(
    state: LazyListState,
    orientation: Orientation,
    dragged: Rc<Cell<f32>>,
    clicks: Rc<Cell<i32>>,
) -> KompozTestRule {
    KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let (state, dragged, clicks) = (state.clone(), dragged.clone(), clicks.clone());
            let drag = remember_draggable_state(move |d| dragged.set(dragged.get() + d));
            Box(
                modifier = Modifier.fill_max_size().draggable(drag, orientation),
                content = move || {
                    let clicks = clicks.clone();
                    LazyRow(
                        modifier = Modifier.fill_max_width().height(100.dp()),
                        state = Some(state.clone()),
                        content = move |this: &mut LazyListScope| {
                            let clicks = clicks.clone();
                            this.items(20, move |_| {
                                let clicks = clicks.clone();
                                Box(modifier = Modifier.size(100.dp()).clickable(move || clicks.set(clicks.get() + 1)));
                            });
                        },
                    );
                },
            );
        }),
        IntSize::new(400, 400),
    )
}

/// The user's Windows test (the showcase's narrow window, its rows in a ModalNavigationDrawer's content): a mouse
/// drags a row past a finger's slop, a draggable around it past a mouse's own (a 36th of a pixel), so on the first
/// pixel the drawer took every drag on the row. A draggable around waits while the row, waiting for its slop, can
/// scroll the way the mouse goes (as with a finger both wait for the same slop, the row seeing each move first);
/// where it can't (at its start, dragged towards it), the draggable takes the drag at once. Touch as Compose's.
fn a_mouse_drag_on_a_row_is_the_rows_not_a_draggable_around_it() {
    let state = LazyListState::new(0, 0);
    let (dragged, clicks) = (Rc::new(Cell::new(0.0f32)), Rc::new(Cell::new(0)));
    let rule = row_in_draggable_rule(state.clone(), Orientation::Horizontal, dragged.clone(), clicks.clone());
    // A pixel at a time, three moves a frame: the row's, as far as the mouse went past the slop.
    mouse_drag_by_pixels(&rule, at(300.0, 50.0), at(200.0, 50.0), 3);
    let row = scrolled(&state);
    assert!((90..=100).contains(&row) && dragged.get() == 0.0, "row {row}, around {}", dragged.get());
    // A click with a pixel's jitter (short of the row's slop): a click, nothing dragged.
    let h = rule.host();
    h.pointer_down(at(150.0, 50.0), -1, 0, PointerType::Mouse);
    h.pointer_move(at(149.0, 50.0), -1, 0);
    rule.advance_frame();
    h.pointer_move(at(148.0, 51.0), -1, 0);
    rule.advance_frame();
    h.pointer_up(at(148.0, 51.0), -1, 0);
    rule.wait_for_idle();
    assert_eq!((clicks.get(), scrolled(&state), dragged.get()), (1, row, 0.0));
    // Back to its start by the mouse (the row can scroll back): still the row's. (Just to it: past it, its overscroll
    // would still be going back as the next press comes, which a scrollable takes at once.)
    let slop = ViewConfiguration::default().touch_slop;
    mouse_drag_by_pixels(&rule, at(100.0, 50.0), at(100.0 + row as f32 + slop, 50.0), 3);
    assert_eq!((scrolled(&state), dragged.get()), (0, 0.0));
    // At its start, dragged on to the right: the row can't, the draggable around takes it at once.
    mouse_drag_by_pixels(&rule, at(100.0, 50.0), at(200.0, 50.0), 3);
    assert!(scrolled(&state) == 0 && dragged.get() > 99.0, "around {}", dragged.get());
    // A finger: as Compose's (the row's).
    dragged.set(0.0);
    h.pointer_down(at(300.0, 50.0), -1, 0, PointerType::Touch);
    for i in 1..=20 {
        rule.advance_frame();
        h.pointer_move(at(300.0 - 5.0 * i as f32, 50.0), -1, 0);
    }
    rule.advance_time_by(200);
    h.pointer_up(at(200.0, 50.0), -1, 0);
    rule.wait_for_idle();
    assert!(scrolled(&state) > 90 && dragged.get() == 0.0, "{} {}", scrolled(&state), dragged.get());

    // Around it a vertical draggable (a sheet): a sideways drag whose first pixel slants is the row's too.
    let state = LazyListState::new(0, 0);
    let dragged = Rc::new(Cell::new(0.0f32));
    let rule = row_in_draggable_rule(state.clone(), Orientation::Vertical, dragged.clone(), Rc::new(Cell::new(0)));
    let h = rule.host();
    h.pointer_move(at(300.0, 50.0), -1, 0);
    h.pointer_down(at(300.0, 50.0), -1, 0, PointerType::Mouse);
    h.pointer_move(at(299.0, 51.0), -1, 0);
    rule.advance_frame();
    for x in (200..299).rev() {
        h.pointer_move(at(x as f32, 51.0), -1, 0);
        if x % 3 == 0 {
            rule.advance_frame();
        }
    }
    rule.advance_time_by(200);
    h.pointer_up(at(200.0, 51.0), -1, 0);
    rule.wait_for_idle();
    assert!(scrolled(&state) > 90 && dragged.get() == 0.0, "{} {}", scrolled(&state), dragged.get());
    // Up and down: the sheet's.
    mouse_drag_by_pixels(&rule, at(200.0, 50.0), at(200.0, 150.0), 3);
    assert!(dragged.get() > 99.0, "{}", dragged.get());
}

/// What an app bar that scrolls away does (Material's `enterAlwaysScrollBehavior`): its height offset, -`64` to 0,
/// takes the scrolls before the content does, both ways.
struct EnterAlwaysBar(MutableState<f32>);

impl NestedScrollConnection for EnterAlwaysBar {
    fn on_pre_scroll(&self, available: Offset, _: NestedScrollSource) -> Offset {
        let before = self.0.peek();
        let after = (before + available.y).clamp(-64.0, 0.0);
        self.0.set(after);
        Offset::new(0.0, after - before)
    }
}

/// A wheel's notch at `p` (down positive), 40 ms on (a hand's pace: the next one comes while it still scrolls).
fn notch(rule: &KompozTestRule, p: Offset, down: f32) {
    rule.host().scroll(p, Offset::new(0.0, down));
    rule.advance_time_by(40);
}

/// The user's Windows test (the showcase's home screen in a narrow window): under an app bar that scrolls away a
/// page a little taller than its room (44 px), which fits once the bar has gone. Scrolled down by the wheel, the bar
/// went and the page fitted; Compose's wheel goes only to a scrollable that can scroll that way, so the page,
/// unable to either way, let every turn by and the bar never came back (the page stuck: by the wheel, a drag, its
/// scrollbar). A turn no scrollable takes goes to the nested scroll chain around the one under the pointer.
fn a_wheel_brings_back_an_app_bar_the_page_fits_without() {
    let bar = mutable_state_of(0.0f32);
    let page = ScrollState::new(0);
    let (b, p) = (bar.clone(), page.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let (b, p) = (b.clone(), p.clone());
            let connection: Rc<dyn NestedScrollConnection> = remember(|| Rc::new(EnterAlwaysBar(b.clone())));
            Column(
                modifier = Modifier.fill_max_size().nested_scroll(connection),
                content = move || {
                    Box(modifier = Modifier.fill_max_width().height((64.0 + b.get()).dp()));
                    let p = p.clone();
                    Column(
                        modifier = Modifier.fill_max_width().weight(1.0).vertical_scroll(&p),
                        content = || Box(modifier = Modifier.fill_max_width().height(380.dp())),
                    );
                },
            );
        }),
        IntSize::new(400, 400),
    );
    let at_page = at(200.0, 200.0);
    rule.host().pointer_move(at_page, -1, 0);
    assert_eq!((bar.peek(), page.value(), page.max_value()), (0.0, 0, 44));
    for _ in 0..6 {
        notch(&rule, at_page, 1.0);
    }
    rule.wait_for_idle();
    assert_eq!((bar.peek(), page.value(), page.max_value()), (-64.0, 0, 0), "the bar gone, the page fits");
    for _ in 0..6 {
        notch(&rule, at_page, -1.0);
    }
    rule.wait_for_idle();
    assert_eq!((bar.peek(), page.value(), page.max_value()), (0.0, 0, 44), "the bar back");
    // Down and up again, notch by notch, settled between.
    wheel(&rule, at_page, at(0.0, 1.0));
    assert_eq!(bar.peek(), -64.0);
    wheel(&rule, at_page, at(0.0, -1.0));
    assert_eq!((bar.peek(), page.max_value()), (0.0, 44));
}

/// A 400 × 400 HorizontalPager of 3 pages, each a vertical scroll of `heights[page]` px, telling its page and each
/// page's scroll.
fn pager_of_pages_rule(
    heights: [i32; 3],
    page: Rc<Cell<i32>>,
    scrolls: Rc<RefCell<Vec<ScrollState>>>,
) -> KompozTestRule {
    KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let state = remember_pager_state(page_count = || 3);
            page.set(state.current_page());
            let scrolls = scrolls.clone();
            HorizontalPager(
                state = state.clone(),
                modifier = Modifier.fill_max_size(),
                page_content = move |p| {
                    let scroll = remember_scroll_state();
                    {
                        let mut s = scrolls.borrow_mut();
                        if s.len() <= p as usize {
                            s.resize(p as usize + 1, scroll.clone());
                        }
                        s[p as usize] = scroll.clone();
                    }
                    Column(
                        modifier = Modifier.fill_max_size().vertical_scroll(&scroll),
                        content = move || Box(modifier = Modifier.fill_max_width().height(heights[p as usize].dp())),
                    );
                },
            );
        }),
        IntSize::new(400, 400),
    )
}

/// The user's Windows test: a vertical wheel's turn went to a horizontal scrollable where no vertical one around it
/// (above it) scrolled, so a HorizontalPager of pages that scroll vertically turned its page at a page's end, and,
/// scrolling then, took every turn after it. A vertical turn isn't a horizontal one's where a vertical scrollable
/// under the pointer, around it or inside it, can scroll; one it took doesn't keep the turns from a vertical one
/// that can take them.
fn a_vertical_wheel_is_a_vertical_pages_in_a_horizontal_pager() {
    let page = Rc::new(Cell::new(0));
    let scrolls = Rc::new(RefCell::new(Vec::new()));
    let rule = pager_of_pages_rule([800, 800, 800], page.clone(), scrolls.clone());
    let p = at(200.0, 200.0);
    rule.host().pointer_move(p, -1, 0);
    // Down past the page's end, notch by notch at a hand's pace: the page's, the pager staying.
    for _ in 0..12 {
        notch(&rule, p, 1.0);
    }
    rule.wait_for_idle();
    assert_eq!((page.get(), scrolls.borrow()[0].value()), (0, 400));
    // And back up.
    for _ in 0..12 {
        notch(&rule, p, -1.0);
    }
    rule.wait_for_idle();
    assert_eq!((page.get(), scrolls.borrow()[0].value()), (0, 0));
}

/// A vertical turn a horizontal row took (over a card that fits, nothing scrolling vertically there) doesn't keep the
/// next turns, coming while it still scrolls, from the card that came under the pointer and scrolls vertically.
fn a_row_scrolling_by_a_vertical_turn_leaves_the_next_to_a_vertical_card() {
    let row = LazyListState::new(0, 0);
    let card = ScrollState::new(0);
    let (r, c) = (row.clone(), card.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let c = c.clone();
            LazyRow(
                modifier = Modifier.fill_max_width().height(100.dp()),
                state = Some(r.clone()),
                content = move |this: &mut LazyListScope| {
                    let c = c.clone();
                    this.items(20, move |i| {
                        let scroll = if i == 1 { c.clone() } else { remember_scroll_state() };
                        let tall = if i == 0 { 100 } else { 300 };
                        Column(
                            modifier = Modifier.size(100.dp()).vertical_scroll(&scroll),
                            content = move || Box(modifier = Modifier.fill_max_width().height(tall.dp())),
                        );
                    });
                },
            );
        }),
        IntSize::new(400, 400),
    );
    let p = at(95.0, 50.0);
    rule.host().pointer_move(p, -1, 0);
    notch(&rule, p, 1.0);
    for _ in 0..3 {
        notch(&rule, p, 1.0);
    }
    rule.wait_for_idle();
    assert_eq!(scrolled(&row), 64);
    assert!(card.value() > 0, "{}", card.value());
}
