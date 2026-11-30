//! compose-data-table's DataTable: the C++ Kompoz's tests by name (kompoz_tests.cpp, "Data tables").

#![allow(non_snake_case)]

#[path = "../../kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_datatable::*;
use kompoz_foundation::lazy::LazyListScope;
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_material3::Text;
use kompoz_runtime::*;
use kompoz_test::KompozTestRule;
use kompoz_ui::input::PointerType;
use kompoz_ui::semantics::SemanticsProperties;
use kompoz_ui::*;
use std::cell::RefCell;
use std::rc::Rc;

tests!(data_table_columns_rows_header_sorting_and_resizing, data_table_frozen_columns_stay_as_it_scrolls_sideways);

fn near(a: f32, b: f32, by: f32) -> bool {
    (a - b).abs() <= by
}

/// A text's own bounds (a clickable row merges its cells).
fn bounds(rule: &KompozTestRule, text: &str) -> Rect {
    named_args!(rule.on_node_with_text(text, use_unmerged_tree = true)).get_bounds_in_root()
}

fn exists(rule: &KompozTestRule, text: &str) -> bool {
    named_args!(rule.on_node_with_text(text, use_unmerged_tree = true)).exists()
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

#[derive(Clone)]
struct Order {
    no: i32,
    who: String,
    total: i32,
}

fn data_table_columns_rows_header_sorting_and_resizing() {
    let rows: Vec<Order> = (1..=40).map(|i| Order { no: i, who: format!("müşteri {i}"), total: i * 1000 }).collect();
    let (sort_index, ascending) = (mutable_state_of(-1), mutable_state_of(true));
    let clicked = Rc::new(RefCell::new(Vec::<i32>::new()));
    let state = DataTableState::new();
    let (si, up, cl, st) = (sort_index.clone(), ascending.clone(), clicked.clone(), state.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let (si2, up2) = (si.clone(), up.clone());
            let (no, who, total) = (|| Text("No"), || Text("Müşteri"), || Text("Tutar"));
            let columns = vec![
                named_args!(DataColumn(width = TableColumnWidth::Fixed(60.dp()), header = no)),
                named_args!(DataColumn(
                    on_sort = Some(Rc::new(move |i: i32, a: bool| {
                        si2.set(i);
                        up2.set(a);
                    }) as Rc<dyn Fn(i32, bool)>),
                    header = who
                )),
                named_args!(DataColumn(alignment = Alignment::End, width = TableColumnWidth::Wrap, header = total)),
            ];
            let (rows, cl) = (rows.clone(), cl.clone());
            let cells = |o: Order| {
                move || {
                    let (a, b, c) = (o.no.to_string(), o.who.clone(), o.total.to_string());
                    data_table_cell(move || Text(a.clone()));
                    data_table_cell(move || Text(b.clone()));
                    data_table_cell(move || Text(c.clone()));
                }
            };
            DataTable(
                columns,
                modifier = Modifier.size_wh(400.dp(), 300.dp()),
                state = Some(st.clone()),
                sort_column_index = si.get(),
                sort_ascending = up.get(),
                content = move |s: &mut LazyListScope| {
                    let cl = cl.clone();
                    named_args!(s.items_list(
                        rows.clone(),
                        key = Some(Rc::new(|o: &Order| o.no.into())
                            as Rc<dyn for<'a> Fn(&'a Order) -> kompoz_foundation::lazy::layout::LazyKey>),
                        item_content = move |o: &Order| {
                            let (cl, o) = (cl.clone(), o.clone());
                            let no = o.no;
                            named_args!(data_table_row(
                                on_click = Some(Rc::new(move || cl.borrow_mut().push(no)) as Rc<dyn Fn()>),
                                content = cells(o)
                            ));
                        },
                    ));
                },
            );
        }),
        IntSize::new(400, 800),
    );
    // The header above the rows (56 dp), the rows 52 dp; the cells 16 dp in from their columns' starts.
    assert!(near(bounds(&rule, "No").left, 16.0, 1.0) && bounds(&rule, "No").top < 56.0);
    assert!(near(bounds(&rule, "müşteri 1").left, 60.0 + 16.0, 1.0), "{:?}", bounds(&rule, "müşteri 1"));
    assert!(!exists(&rule, "40000")); // (not composed: far down)
    // Tutar: a Wrap column at the end, its cells right-aligned (to 16 dp short of the table's end).
    let total = bounds(&rule, "1000");
    assert!(near(total.right, 400.0 - 16.0, 1.0), "{total:?}");
    let first = bounds(&rule, "müşteri 1");
    assert!(first.top > 56.0 && first.top < 56.0 + 52.0);
    // Only the rows in view (and a few more) are composed; scrolled, the header stays.
    assert!(!exists(&rule, "müşteri 30"));
    swipe(&rule, Offset::new(200.0, 280.0), Offset::new(200.0, 80.0));
    assert!(bounds(&rule, "No").top < 56.0 && !exists(&rule, "müşteri 1"));
    state.list_state().request_scroll_to_item(0);
    rule.wait_for_idle();
    // A click on a sortable header sorts by it, ascending; again, descending; a row's click.
    rule.on_node_with_text("Müşteri").perform_click();
    assert!(sort_index.get() == 1 && ascending.get());
    rule.on_node_with_text("Müşteri").perform_click();
    assert!(sort_index.get() == 1 && !ascending.get());
    rule.on_node_with_text("müşteri 2").perform_click();
    assert_eq!(*clicked.borrow(), [2]);
    // The first column's end dragged 40 dp right (less the touch slop): wider, the flexible one gives way.
    let h = rule.host();
    h.pointer_down(Offset::new(60.0, 28.0), -1, 0, PointerType::Mouse);
    for k in 1..=10 {
        rule.advance_frame();
        h.pointer_move(Offset::new(60.0 + 4.0 * k as f32, 28.0), -1, 0);
    }
    h.pointer_up(Offset::new(100.0, 28.0), -1, 0);
    rule.wait_for_idle();
    let widened = state.column_width(0).map_or(0.0, |w| w.0);
    assert!(widened > 85.0 && widened <= 100.0, "{widened}");
    assert!(near(bounds(&rule, "müşteri 1").left, widened + 16.0, 1.0));
    let saved = DataTableState::restore(&state.save()).expect("restored");
    assert!(saved.column_width(0).is_some_and(|w| near(w.0, widened, 0.01)));
}

fn data_table_frozen_columns_stay_as_it_scrolls_sideways() {
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(|| {
            let columns: Vec<DataColumn> = (0..6)
                .map(|c| {
                    let header = move || Text(format!("başlık {c}"));
                    named_args!(DataColumn(width = TableColumnWidth::Fixed(150.dp()), header = header))
                })
                .collect();
            DataTable(
                columns,
                modifier = Modifier.size_wh(400.dp(), 300.dp()),
                frozen_columns = 1,
                content = |s: &mut LazyListScope| {
                    for r in 0..3 {
                        s.row_item(r == 1, None, move || {
                            for c in 0..6 {
                                data_table_cell(move || Text(format!("{r}/{c}")));
                            }
                        });
                    }
                },
            );
        }),
        IntSize::new(400, 800),
    );
    assert!(near(bounds(&rule, "1/1").left, 150.0 + 16.0, 1.0));
    swipe(&rule, Offset::new(350.0, 150.0), Offset::new(150.0, 150.0)); // sideways by 200 (less the touch slop)
    let moved = 150.0 + 16.0 - bounds(&rule, "1/1").left;
    assert!(moved > 150.0, "{moved}");
    assert!(near(bounds(&rule, "1/0").left, 16.0, 1.0) && near(bounds(&rule, "başlık 0").left, 16.0, 1.0)); // frozen
    let config = rule.on_node_with_text("1/0").fetch_semantics_node().config();
    assert_eq!(config.get(SemanticsProperties::Selected), Some(true)); // the selected row, said so
}
