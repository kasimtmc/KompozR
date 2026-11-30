//! Jewel's LazyTree: the C++ Kompoz's tests by name (kompoz_tests.cpp, "Trees").

#![allow(non_snake_case)]

#[path = "../../kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_jewel::*;
use kompoz_material3::Text;
use kompoz_runtime::*;
use kompoz_test::KompozTestRule;
use kompoz_ui::input::{Key, KeyModifiers, PointerType};
use kompoz_ui::semantics::SemanticsProperties;
use kompoz_ui::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

tests!(lazy_tree_opens_selects_and_takes_keys, lazy_tree_arrow_opens_and_the_name_beside_it_selects);

/// A text's own bounds (the row's node merges it).
fn bounds(rule: &KompozTestRule, text: &str) -> Rect {
    named_args!(rule.on_node_with_text(text, use_unmerged_tree = true)).get_bounds_in_root()
}

fn lazy_tree_opens_selects_and_takes_keys() {
    let made = Rc::new(Cell::new(0)); // how many times a node's block ran
    let m = made.clone();
    let tree: Tree<String> = build_tree(move |b| {
        let m = m.clone();
        b.add_node("src".to_string(), move |b| {
            m.set(m.get() + 1);
            b.add_leaf("main.cpp".to_string());
            b.add_node("ui".to_string(), |b| b.add_leaf("list.cpp".to_string()));
        });
        b.add_leaf("README.md".to_string());
    });
    let state = TreeState::new();
    let doubles = Rc::new(RefCell::new(Vec::<String>::new()));
    let chosen = Rc::new(Cell::new(0usize));
    let (s, dd, ch) = (state.clone(), doubles.clone(), chosen.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let (dd, ch) = (dd.clone(), ch.clone());
            LazyTree(
                tree.clone(),
                modifier = Modifier.fill_max_size(),
                tree_state = Some(s.clone()),
                on_element_double_click =
                    Some(Rc::new(move |e: &TreeElement<String>| dd.borrow_mut().push(e.data.clone()))
                        as Rc<dyn Fn(&TreeElement<String>)>),
                on_selection_change =
                    Some(Rc::new(move |s: Vec<TreeElement<String>>| ch.set(s.len()))
                        as Rc<dyn Fn(Vec<TreeElement<String>>)>),
                node_content = |e: &TreeElement<String>| Text(e.data.clone()),
            );
        }),
        IntSize::new(300, 600),
    );
    assert!(rule.on_node_with_text("src").exists() && rule.on_node_with_text("README.md").exists());
    assert!(!rule.on_node_with_text("main.cpp").exists());
    assert_eq!(made.get(), 0); // not opened yet: its children not made
    let host = rule.host();
    let double_click = |text: &str| {
        // two clicks 50 ms apart
        let at = bounds(&rule, text).center();
        for _ in 0..2 {
            host.pointer_down(at, -1, 0, PointerType::Mouse);
            rule.advance_frame();
            host.pointer_up(at, -1, 0);
            rule.advance_frame();
            rule.advance_frame();
        }
    };
    double_click("src"); // opens it
    rule.wait_for_idle();
    assert!(rule.on_node_with_text("main.cpp").exists() && made.get() == 1 && *doubles.borrow() == ["src"]);
    assert!(state.is_node_open("src") && state.is_selected("src") && chosen.get() == 1);
    assert!((bounds(&rule, "main.cpp").left - bounds(&rule, "src").left - 20.0).abs() <= 1.0);
    // To accessibility services: open, with an action that closes it.
    let config = rule.on_node_with_text("src").fetch_semantics_node().config();
    assert_eq!(config.get(SemanticsProperties::StateDescription).as_deref(), Some("Expanded"));
    let actions = config.get(kompoz_ui::semantics::SemanticsActions::CustomActions).unwrap_or_default();
    assert!(actions.len() == 1 && actions[0].label == "Collapse");
    assert_eq!(config.get(SemanticsProperties::Selected), Some(true));
    // The keys: down the rows, into ui (Right opens it, Right again goes in), back out (Left, Left closes it).
    let key = |k: Key, m: KeyModifiers| {
        host.key_down(k, m);
        host.key_up(k, m);
        rule.wait_for_idle();
    };
    key(Key::DirectionDown, KeyModifiers::None);
    assert!(state.is_selected("main.cpp") && !state.is_selected("src"));
    key(Key::DirectionDown, KeyModifiers::None);
    key(Key::DirectionRight, KeyModifiers::None);
    assert!(rule.on_node_with_text("list.cpp").exists());
    key(Key::DirectionRight, KeyModifiers::None);
    assert!(state.is_selected("list.cpp"));
    key(Key::DirectionLeft, KeyModifiers::None);
    assert!(state.is_selected("ui"));
    key(Key::DirectionLeft, KeyModifiers::None);
    assert!(!rule.on_node_with_text("list.cpp").exists() && !state.is_node_open("ui"));
    key(Key::MoveEnd, KeyModifiers::None);
    assert!(state.is_selected("README.md"));
    key(Key::Enter, KeyModifiers::None);
    assert_eq!(*doubles.borrow(), ["src", "README.md"]);
    // Several: Shift+Up extends from README.md, Ctrl+click adds one, Ctrl+A all.
    key(Key::DirectionUp, KeyModifiers::Shift);
    assert!(state.is_selected("README.md") && state.is_selected("ui") && chosen.get() == 2);
    host.set_keyboard_modifiers(KeyModifiers::Ctrl);
    rule.advance_time_by(400); // (not a double click)
    rule.on_node_with_text("src").perform_click();
    host.set_keyboard_modifiers(KeyModifiers::None);
    assert!(state.is_selected("src") && chosen.get() == 3, "{}", chosen.get());
    key(Key::A, KeyModifiers::Ctrl);
    assert!(chosen.get() == 4 && state.selected_keys().len() == 4);
    // From code: open and close by id.
    state.toggle_node("src");
    rule.wait_for_idle();
    assert!(!rule.on_node_with_text("main.cpp").exists());
    state.open_nodes_of(["src", "ui"]);
    rule.wait_for_idle();
    assert!(rule.on_node_with_text("list.cpp").exists() && made.get() == 1);
    let saved = TreeState::restore(&state.save()).expect("restored");
    assert!(saved.is_node_open("ui") && saved.is_selected("README.md"));
}

fn lazy_tree_arrow_opens_and_the_name_beside_it_selects() {
    let tree: Tree<String> = build_tree(|b| {
        b.add_node("src".to_string(), |b| b.add_leaf("main.cpp".to_string()));
        b.add_leaf("README.md".to_string());
    });
    let state = TreeState::new();
    let s = state.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            LazyTree(
                tree.clone(),
                modifier = Modifier.fill_max_size(),
                tree_state = Some(s.clone()),
                node_content = |e: &TreeElement<String>| Text(e.data.clone()),
            );
        }),
        IntSize::new(400, 600),
    );
    let touch = |at: Offset| {
        rule.host().pointer_down(at, -1, 0, PointerType::Touch);
        rule.advance_frame();
        rule.host().pointer_up(at, -1, 0);
        rule.wait_for_idle();
        rule.advance_time_by(400); // (not a double tap)
    };
    let label = bounds(&rule, "src");
    touch(Offset::new(label.left - 12.0, label.center().y)); // the arrow: opens it, selects nothing
    assert!(state.is_node_open("src") && state.selected_keys().is_empty());
    touch(Offset::new(label.left + 2.0, label.center().y)); // the name's first letter, within the arrow's touch reach
    assert!(state.is_node_open("src") && state.is_selected("src"));
}
