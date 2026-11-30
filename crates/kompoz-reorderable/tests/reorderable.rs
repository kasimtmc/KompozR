//! Calvin-LL's Reorderable: the C++ Kompoz's tests by name (kompoz_tests.cpp, "Reorderable lists" and
//! `reorderable_grids_move_cells_across_lines_and_lanes`).

#![allow(non_snake_case)]

#[path = "../../kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_foundation::lazy::grid::{
    GridCells, LazyGridItemInfo, LazyGridScope, LazyVerticalGrid, remember_lazy_grid_state,
};
use kompoz_foundation::lazy::layout::LazyKey;
use kompoz_foundation::lazy::staggeredgrid::{
    LazyStaggeredGridItemInfo, LazyStaggeredGridScope, LazyVerticalStaggeredGrid, StaggeredGridCells,
    remember_lazy_staggered_grid_state,
};
use kompoz_foundation::lazy::{LazyColumn, LazyListItemInfo, LazyListScope, LazyRow, remember_lazy_list_state};
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_material3::Text;
use kompoz_reorderable::*;
use kompoz_runtime::*;
use kompoz_test::KompozTestRule;
use kompoz_ui::input::PointerType;
use kompoz_ui::platform::LocalLayoutDirection;
use kompoz_ui::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

tests!(
    reorderable_lazy_column_moves_the_dragged_item_past_the_middles,
    reorderable_item_drawn_over_the_others_while_dragged,
    reorderable_lazy_column_scrolls_near_its_end,
    reorderable_long_press_handle_lets_a_finger_scroll,
    reorderable_column_settles_the_move_when_let_go,
    reorderable_lists_reversed_and_right_to_left,
    reorderable_grids_move_cells_across_lines_and_lanes,
);

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1.0
}

fn bounds(rule: &KompozTestRule, tag: &str) -> Rect {
    rule.on_node_with_tag(tag).get_bounds_in_root()
}

fn key_of(v: &i32) -> LazyKey {
    (*v).into()
}

/// Moves `from`'s element to `to`'s place (an `on_move` as apps write it).
fn mover(list: &SnapshotStateList<i32>, from: i32, to: i32) {
    let v = list.remove_at(from as usize);
    list.add_at(to as usize, v);
}

/// A list of 50 dp items whose handles are the items themselves (C++'s `reorderableList`).
#[kompozable]
fn ReorderableList(items: SnapshotStateList<i32>, moves: Rc<Cell<i32>>, list_modifier: Modifier, long_press: bool) {
    let list = remember_lazy_list_state();
    let (it, mv) = (items.clone(), moves.clone());
    let reorder = remember_reorderable_lazy_list_state(
        list.clone(),
        on_move = move |from: LazyListItemInfo, to: LazyListItemInfo| {
            mv.set(mv.get() + 1);
            mover(&it, from.index(), to.index());
            async {}
        },
    );
    let item = move |v: &i32| {
        let v = *v;
        ReorderableItem(
            reorder.clone(),
            v,
            content = move |is_dragging: bool| {
                let handle =
                    if long_press { Modifier.long_press_draggable_handle() } else { Modifier.draggable_handle() };
                Box(
                    modifier = handle.fill_max_width().height(50.dp()).test_tag(format!("item{v}")),
                    content = || {
                        Text(if is_dragging { "sürükleniyor" } else { "duruyor" });
                    },
                );
            },
        );
    };
    let item = Rc::new(item);
    LazyColumn(
        modifier = list_modifier,
        state = Some(list),
        content = move |s: &mut LazyListScope| {
            let item = item.clone();
            named_args!(s.items_list(
                items.clone(),
                key = Some(Rc::new(key_of) as Rc<dyn for<'a> Fn(&'a i32) -> LazyKey>),
                item_content = move |v: &i32| item(v)
            ));
        },
    );
}

fn list_rule(
    items: &SnapshotStateList<i32>,
    moves: &Rc<Cell<i32>>,
    modifier: Modifier,
    long_press: bool,
) -> KompozTestRule {
    let (items, moves) = (items.clone(), moves.clone());
    KompozTestRule::with_viewport(
        kompozable_lambda!(move || ReorderableList(items.clone(), moves.clone(), modifier.clone(), long_press)),
        IntSize::new(400, 800),
    )
}

fn reorderable_lazy_column_moves_the_dragged_item_past_the_middles() {
    let items = mutable_state_list_of(vec![1, 2, 3, 4, 5]);
    let moves = Rc::new(Cell::new(0));
    let rule = list_rule(&items, &moves, Modifier.fill_max_size(), false);
    let host = rule.host();
    host.pointer_down(Offset::new(200.0, 25.0), -1, 0, PointerType::Touch);
    for y in (25..=145).step_by(10) {
        // its bottom (50 + 120) past item 3's middle (125), not item 4's (175)
        rule.advance_frame();
        host.pointer_move(Offset::new(200.0, y as f32), -1, 0);
    }
    rule.advance_frame();
    rule.advance_frame();
    assert_eq!(items.to_vec(), [2, 3, 1, 4, 5]);
    assert!(rule.on_node_with_text("sürükleniyor").exists());
    rule.advance_time_by(600); // the others glide up into its old place...
    assert!(near(bounds(&rule, "item2").top, 0.0) && near(bounds(&rule, "item3").top, 50.0));
    // Back up (the touch slop not followed): its top, 82, still under item 3's middle, 75: it stays.
    for y in (115..=145).rev().step_by(10) {
        rule.advance_frame();
        host.pointer_move(Offset::new(200.0, y as f32), -1, 0);
    }
    rule.advance_frame();
    assert_eq!(items.to_vec(), [2, 3, 1, 4, 5]);
    for y in (35..=115).rev().step_by(10) {
        // its top (2) above item 2's middle (25): first
        rule.advance_frame();
        host.pointer_move(Offset::new(200.0, y as f32), -1, 0);
    }
    rule.advance_frame();
    rule.advance_frame();
    assert_eq!(items.to_vec(), [1, 2, 3, 4, 5]);
    host.pointer_up(Offset::new(200.0, 35.0), -1, 0);
    rule.wait_for_idle();
    assert!(!rule.on_node_with_text("sürükleniyor").exists());
    assert!(near(bounds(&rule, "item1").top, 0.0) && near(bounds(&rule, "item2").top, 50.0));
    let after = rule.draw();
    assert_eq!(after.layers, 0); // settled: drawn as the others
}

fn reorderable_item_drawn_over_the_others_while_dragged() {
    let items = mutable_state_list_of(vec![1, 2, 3]);
    let moves = Rc::new(Cell::new(0));
    let rule = list_rule(&items, &moves, Modifier.fill_max_size(), false);
    let host = rule.host();
    host.pointer_down(Offset::new(200.0, 25.0), -1, 0, PointerType::Touch);
    for y in (25..=60).step_by(5) {
        rule.advance_frame();
        host.pointer_move(Offset::new(200.0, y as f32), -1, 0);
    }
    rule.advance_frame();
    // The item's node in the list (the ReorderableItem's Box) is ordered last: drawn and hit over the others.
    let item = rule.on_node_with_tag("item1").layout_node().parent().expect("in the ReorderableItem");
    let list = item.parent().expect("in the list");
    let order = list.z_sorted_children();
    assert!(order.len() == 3 && Rc::ptr_eq(order.last().unwrap(), &item));
    host.pointer_up(Offset::new(200.0, 60.0), -1, 0);
    rule.wait_for_idle();
}

fn reorderable_lazy_column_scrolls_near_its_end() {
    let items = mutable_state_list_of((1..=12).collect::<Vec<i32>>());
    let moves = Rc::new(Cell::new(0));
    let rule = list_rule(&items, &moves, Modifier.fill_max_width().height(200.dp()), false);
    let host = rule.host();
    host.pointer_down(Offset::new(200.0, 25.0), -1, 0, PointerType::Touch);
    for y in (25..=175).step_by(10) {
        // into the last 48 dp of the list, and held there
        rule.advance_frame();
        host.pointer_move(Offset::new(200.0, y as f32), -1, 0);
    }
    rule.advance_time_by(1500);
    // The list scrolled on to its end, the item going along with it (moved down each time).
    let now = items.to_vec();
    assert!(now[now.len() - 1] == 1 || now[now.len() - 2] == 1, "{now:?}");
    assert!(moves.get() >= 8, "{}", moves.get());
    assert!(rule.on_node_with_tag("item12").exists());
    host.pointer_up(Offset::new(200.0, 175.0), -1, 0);
    rule.wait_for_idle();
    assert!(rule.on_node_with_tag("item1").exists());
}

fn reorderable_long_press_handle_lets_a_finger_scroll() {
    let items = mutable_state_list_of((1..=10).collect::<Vec<i32>>());
    let moves = Rc::new(Cell::new(0));
    let rule = list_rule(&items, &moves, Modifier.fill_max_width().height(200.dp()), true);
    let before = bounds(&rule, "item4").top;
    let host = rule.host();
    // At once: the list scrolls.
    host.pointer_down(Offset::new(200.0, 150.0), -1, 0, PointerType::Touch);
    for i in 1..=10 {
        rule.advance_frame();
        host.pointer_move(Offset::new(200.0, 150.0 - 10.0 * i as f32), -1, 0);
    }
    host.pointer_up(Offset::new(200.0, 50.0), -1, 0);
    rule.wait_for_idle();
    assert!(moves.get() == 0 && bounds(&rule, "item4").top < before - 90.0);
    // The first item all in view, picked up after a long press.
    let top = (1..=10)
        .map(|v| format!("item{v}"))
        .filter(|t| rule.on_node_with_tag(t).exists())
        .map(|t| bounds(&rule, &t).top)
        .find(|&y| (0.0..100.0).contains(&y))
        .expect("an item in view");
    host.pointer_down(Offset::new(200.0, top + 25.0), -1, 0, PointerType::Touch);
    rule.advance_time_by(600); // held: picked up
    assert!(rule.on_node_with_text("sürükleniyor").exists());
    let mut y = top + 25.0;
    while y <= top + 95.0 {
        rule.advance_frame();
        host.pointer_move(Offset::new(200.0, y), -1, 0);
        y += 10.0;
    }
    rule.advance_frame();
    rule.advance_frame();
    assert!(moves.get() >= 1);
    host.pointer_up(Offset::new(200.0, top + 95.0), -1, 0);
    rule.wait_for_idle();
}

fn reorderable_column_settles_the_move_when_let_go() {
    let cities = mutable_state_of(vec!["Ankara".to_string(), "Bursa".into(), "Çorum".into(), "Denizli".into()]);
    let settled = Rc::new(RefCell::new(Vec::<(i32, i32)>::new()));
    let steps = Rc::new(Cell::new(0));
    let (c, st, sp) = (cities.clone(), settled.clone(), steps.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let (c2, st, sp) = (c.clone(), st.clone(), sp.clone());
            let item = |_: i32, city: &String, _: bool| {
                let city = city.clone();
                key(&city.clone(), || {
                    let city = city.clone();
                    ReorderableLinearItem(
                        content = move |is_dragging: bool| {
                            let shown = if is_dragging { format!("{city} sürükleniyor") } else { city.clone() };
                            Box(
                                modifier = Modifier.draggable_handle().size_wh(200.dp(), 40.dp()).test_tag(&city),
                                content = || {
                                    Text(shown.clone());
                                },
                            );
                        },
                    );
                });
            };
            ReorderableColumn(
                c.get(),
                on_settle = move |from: i32, to: i32| {
                    st.borrow_mut().push((from, to));
                    let mut v = c2.get();
                    let moved = v.remove(from as usize);
                    v.insert(to as usize, moved);
                    c2.set(v);
                },
                on_move = move || sp.set(sp.get() + 1),
                vertical_arrangement = Arrangement::spaced_by(10.dp()),
                content = item,
            );
        }),
        IntSize::new(400, 800),
    );
    assert!(near(bounds(&rule, "Çorum").top, 100.0));
    let host = rule.host();
    host.pointer_down(Offset::new(100.0, 20.0), -1, 0, PointerType::Touch);
    for y in (20..=130).step_by(10) {
        // Ankara (40 high) past Bursa's middle (70) and Çorum's (120)
        rule.advance_frame();
        host.pointer_move(Offset::new(100.0, y as f32), -1, 0);
    }
    rule.advance_time_by(500);
    assert!(rule.on_node_with_text("Ankara sürükleniyor").exists());
    assert!(steps.get() == 2 && settled.borrow().is_empty(), "{}", steps.get()); // shown moved; the list not yet
    assert!(near(bounds(&rule, "Bursa").top, 0.0) && near(bounds(&rule, "Çorum").top, 50.0));
    host.pointer_up(Offset::new(100.0, 130.0), -1, 0);
    rule.wait_for_idle();
    assert_eq!(*settled.borrow(), [(0, 2)]);
    assert_eq!(cities.get(), ["Bursa", "Çorum", "Ankara", "Denizli"]);
    assert!(
        near(bounds(&rule, "Ankara").top, 100.0) && near(bounds(&rule, "Denizli").top, 150.0),
        "{:?}",
        ["Ankara", "Bursa", "Çorum", "Denizli"].map(|c| bounds(&rule, c).top)
    );
    assert!(rule.on_node_with_text("Ankara").exists());
}

fn reorderable_lists_reversed_and_right_to_left() {
    // A reversed list (a chat's): item 1 at the bottom, dragged up it goes on to item 2's place.
    let items = mutable_state_list_of(vec![1, 2, 3, 4, 5]);
    let row = mutable_state_list_of(vec![1, 2, 3, 4]);
    let (it, rw) = (items.clone(), row.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let (it, rw) = (it.clone(), rw.clone());
            Column(
                modifier = Modifier.fill_max_size(),
                content = move || {
                    let list = remember_lazy_list_state();
                    let moved = it.clone();
                    let reorder = remember_reorderable_lazy_list_state(
                        list.clone(),
                        on_move = move |from: LazyListItemInfo, to: LazyListItemInfo| {
                            mover(&moved, from.index(), to.index());
                            async {}
                        },
                    );
                    let item = Rc::new(move |v: &i32| {
                        let v = *v;
                        ReorderableItem(
                            reorder.clone(),
                            v,
                            content = move |_: bool| {
                                Box(modifier = Modifier
                                    .draggable_handle()
                                    .fill_max_width()
                                    .height(50.dp())
                                    .test_tag(format!("satır{v}")));
                            },
                        );
                    });
                    let items = it.clone();
                    LazyColumn(
                        modifier = Modifier.fill_max_width().height(250.dp()),
                        state = Some(list),
                        reverse_layout = true,
                        content = move |s: &mut LazyListScope| {
                            let item = item.clone();
                            named_args!(s.items_list(
                                items.clone(),
                                key = Some(Rc::new(key_of) as Rc<dyn for<'a> Fn(&'a i32) -> LazyKey>),
                                item_content = move |v: &i32| item(v)
                            ));
                        },
                    );
                    // Right to left: item 1 at the right; dragged left (its way on) it goes past item 2.
                    let rw = rw.clone();
                    KompozitionLocalProvider(&[LocalLayoutDirection.provides(LayoutDirection::Rtl)], move || {
                        let row_state = remember_lazy_list_state();
                        let moved = rw.clone();
                        let reorder = remember_reorderable_lazy_list_state(
                            row_state.clone(),
                            on_move = move |from: LazyListItemInfo, to: LazyListItemInfo| {
                                mover(&moved, from.index(), to.index());
                                async {}
                            },
                        );
                        let item = Rc::new(move |v: &i32| {
                            let v = *v;
                            ReorderableItem(
                                reorder.clone(),
                                v,
                                content = move |_: bool| {
                                    Box(modifier = Modifier
                                        .draggable_handle()
                                        .width(100.dp())
                                        .fill_max_height()
                                        .test_tag(format!("sütun{v}")));
                                },
                            );
                        });
                        let cells = rw.clone();
                        LazyRow(
                            modifier = Modifier.fill_max_width().height(50.dp()),
                            state = Some(row_state),
                            content = move |s: &mut LazyListScope| {
                                let item = item.clone();
                                named_args!(s.items_list(
                                    cells.clone(),
                                    key = Some(Rc::new(key_of) as Rc<dyn for<'a> Fn(&'a i32) -> LazyKey>),
                                    item_content = move |v: &i32| item(v)
                                ));
                            },
                        );
                    });
                },
            );
        }),
        IntSize::new(400, 800),
    );
    assert!(near(bounds(&rule, "satır1").top, 200.0) && near(bounds(&rule, "sütun1").left, 300.0));
    let host = rule.host();
    let drag = |from: Offset, by: Offset| {
        host.pointer_down(from, -1, 0, PointerType::Touch);
        for k in 1..=10 {
            rule.advance_frame();
            host.pointer_move(from + by * (k as f32 / 10.0), -1, 0);
        }
        rule.advance_frame();
        rule.advance_frame();
        host.pointer_up(from + by, -1, 0);
        rule.wait_for_idle();
    };
    drag(Offset::new(200.0, 225.0), Offset::new(0.0, -70.0));
    assert_eq!(items.to_vec(), [2, 1, 3, 4, 5]);
    assert!(near(bounds(&rule, "satır1").top, 150.0));
    drag(Offset::new(350.0, 275.0), Offset::new(-90.0, 0.0));
    assert_eq!(row.to_vec(), [2, 1, 3, 4]);
    assert!(near(bounds(&rule, "sütun1").left, 200.0));
}

fn reorderable_grids_move_cells_across_lines_and_lanes() {
    let cells = mutable_state_list_of(vec![1, 2, 3, 4, 5, 6]);
    let cards = mutable_state_list_of(vec![1, 2, 3, 4]);
    let (ce, ca) = (cells.clone(), cards.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let (ce, ca) = (ce.clone(), ca.clone());
            Column(
                modifier = Modifier.fill_max_size(),
                content = move || {
                    let grid_state = remember_lazy_grid_state();
                    let moved = ce.clone();
                    let reorder = remember_reorderable_lazy_grid_state(
                        grid_state.clone(),
                        on_move = move |from: LazyGridItemInfo, to: LazyGridItemInfo| {
                            mover(&moved, from.index(), to.index());
                            async {}
                        },
                    );
                    let item = Rc::new(move |v: &i32| {
                        let v = *v;
                        ReorderableItem(
                            reorder.clone(),
                            v,
                            content = move |is_dragging: bool| {
                                Box(
                                    modifier = Modifier
                                        .draggable_handle()
                                        .fill_max_width()
                                        .height(50.dp())
                                        .test_tag(format!("h{v}")),
                                    content = || {
                                        Text(if is_dragging { "taşınıyor".to_string() } else { v.to_string() });
                                    },
                                );
                            },
                        );
                    });
                    let list = ce.clone();
                    LazyVerticalGrid(
                        GridCells::Fixed(3),
                        modifier = Modifier.fill_max_width().height(200.dp()),
                        state = Some(grid_state),
                        content = move |s: &mut LazyGridScope| {
                            let item = item.clone();
                            named_args!(s.items_list(
                                list.clone(),
                                key = Some(Rc::new(key_of) as Rc<dyn for<'a> Fn(&'a i32) -> LazyKey>),
                                item_content = move |v: &i32| item(v)
                            ));
                        },
                    );
                    let staggered = remember_lazy_staggered_grid_state();
                    let moved = ca.clone();
                    let reorder_cards = remember_reorderable_lazy_staggered_grid_state(
                        staggered.clone(),
                        on_move = move |from: LazyStaggeredGridItemInfo, to: LazyStaggeredGridItemInfo| {
                            mover(&moved, from.index(), to.index());
                            async {}
                        },
                    );
                    let card = Rc::new(move |v: &i32| {
                        let v = *v;
                        ReorderableItem(
                            reorder_cards.clone(),
                            v,
                            content = move |_: bool| {
                                Box(modifier = Modifier
                                    .draggable_handle()
                                    .fill_max_width()
                                    .height(Dp(40.0 + 20.0 * v as f32))
                                    .test_tag(format!("k{v}")));
                            },
                        );
                    });
                    let list = ca.clone();
                    LazyVerticalStaggeredGrid(
                        StaggeredGridCells::Fixed(2),
                        modifier = Modifier.fill_max_width().height(300.dp()),
                        state = Some(staggered),
                        content = move |s: &mut LazyStaggeredGridScope| {
                            let card = card.clone();
                            named_args!(s.items_list(
                                list.clone(),
                                key = Some(Rc::new(key_of) as Rc<dyn for<'a> Fn(&'a i32) -> LazyKey>),
                                item_content = move |v: &i32| card(v)
                            ));
                        },
                    );
                },
            );
        }),
        IntSize::new(300, 800),
    );
    let host = rule.host();
    let path = |points: &[Offset]| {
        host.pointer_down(points[0], -1, 0, PointerType::Touch);
        for w in points.windows(2) {
            for k in 1..=6 {
                rule.advance_frame();
                host.pointer_move(w[0] + (w[1] - w[0]) * (k as f32 / 6.0), -1, 0);
                rule.advance_frame();
            }
        }
    };
    // Cell 1 right over cell 2, then down over cell 5 (on the next line): the same drag all the way.
    path(&[Offset::new(50.0, 25.0), Offset::new(160.0, 25.0), Offset::new(160.0, 80.0)]);
    assert_eq!(cells.to_vec(), [2, 3, 4, 5, 1, 6]);
    assert!(rule.on_node_with_text("taşınıyor").exists());
    host.pointer_up(Offset::new(160.0, 80.0), -1, 0);
    rule.wait_for_idle();
    assert!(near(bounds(&rule, "h1").left, 100.0) && near(bounds(&rule, "h1").top, 50.0));
    assert!(near(bounds(&rule, "h2").left, 0.0) && near(bounds(&rule, "h2").top, 0.0));
    // Card 1 (left lane) over card 2 (right lane).
    path(&[Offset::new(75.0, 230.0), Offset::new(225.0, 230.0)]);
    host.pointer_up(Offset::new(225.0, 230.0), -1, 0);
    rule.wait_for_idle();
    assert_eq!(cards.to_vec(), [2, 1, 3, 4]);
    assert!(near(bounds(&rule, "k1").left, 150.0));
}
