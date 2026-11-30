//! dokar3's ChipTextField: the C++ Kompoz's test by name (kompoz_tests_more.cpp).

#![allow(non_snake_case)]

#[path = "../../kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_chiptextfield::*;
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_material3::{Text, TextFieldLabel, TextFieldLabelScope};
use kompoz_runtime::*;
use kompoz_test::KompozTestRule;
use kompoz_ui::input::{Key, KeyModifiers};
use kompoz_ui::*;
use std::cell::RefCell;
use std::rc::Rc;

tests!(default_key_mapping; chip_text_field_makes_chips_of_what_is_typed);

fn key(rule: &KompozTestRule, key: Key) {
    rule.host().key_down(key, KeyModifiers::None);
    rule.host().key_up(key, KeyModifiers::None);
    rule.wait_for_idle();
}

// (Ctrl+A on every platform: `default_key_mapping` gives the fields Linux's mapping, macOS too)
fn select_all(rule: &KompozTestRule) {
    rule.host().key_down(Key::A, KeyModifiers::Ctrl);
    rule.host().key_up(Key::A, KeyModifiers::Ctrl);
    rule.wait_for_idle();
}

// Enter makes a chip of what was typed (none when onSubmit makes none), clearing it; Backspace with nothing typed
// removes the last chip; a chip's × removes it; a chip is edited where it is, and Backspace removes it emptied.
fn chip_text_field_makes_chips_of_what_is_typed() {
    let state: Rc<RefCell<Option<ChipTextFieldState<ChipImpl>>>> = Rc::new(RefCell::new(None));
    let s = state.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let st = remember_chip_text_field_state::<ChipImpl>();
            *s.borrow_mut() = Some(st.clone());
            OutlinedChipTextField(
                st,
                |text: String| if text == "yok" { None } else { Some(Chip(text)) },
                label = Some(Rc::new(|_: &dyn TextFieldLabelScope| Text("Etiketler")) as TextFieldLabel),
                modifier = Modifier.test_tag("alan").width(Dp(360.0)),
            );
        }),
        IntSize::new(400, 800),
    );
    let state = || state.borrow().clone().expect("composed");
    // (the text typed after the chips: the field's own)
    let typed = || {
        rule.host()
            .accessibility_tree()
            .into_iter()
            .find(|n| n.test_tag.as_deref() == Some("alan"))
            .map_or("?".into(), |n| n.value)
    };
    let texts = || state().chips().iter().map(|c| c.text()).collect::<Vec<_>>();
    rule.on_node_with_tag("alan").perform_text_input("kotlin");
    key(&rule, Key::Enter);
    assert!(texts() == ["kotlin"] && typed().is_empty(), "{:?} {:?}", texts(), typed());
    rule.host().text_input("cpp");
    rule.wait_for_idle();
    key(&rule, Key::Enter);
    rule.host().text_input("yok"); // onSubmit makes none: nothing added, the text stays
    rule.wait_for_idle();
    key(&rule, Key::Enter);
    assert!(texts() == ["kotlin", "cpp"] && typed() == "yok", "{:?} {:?}", texts(), typed());
    select_all(&rule);
    key(&rule, Key::Backspace);
    key(&rule, Key::Backspace); // nothing typed: the last chip goes
    assert!(texts() == ["kotlin"] && state().is_text_field_focused(), "{:?}", texts());
    // Edited where it is.
    rule.host().text_input("rust");
    rule.wait_for_idle();
    key(&rule, Key::Enter);
    rule.on_node_with_text("kotlin").perform_click();
    assert_eq!(state().focused_chip_index(), 0);
    select_all(&rule);
    rule.host().text_input("java");
    rule.wait_for_idle();
    assert_eq!(texts(), ["java", "rust"]);
    select_all(&rule);
    key(&rule, Key::Backspace); // emptied...
    key(&rule, Key::Backspace); // ...and removed
    assert_eq!(texts(), ["rust"]);
    // Its ×.
    rule.on_node_with_content_description("Remove").perform_click();
    assert!(texts().is_empty());
    // Typed and Enter in the same frame (an input method's commit and its Enter together): still a chip.
    rule.on_node_with_tag("alan").perform_click();
    rule.host().text_input("hızlı");
    rule.host().key_down(Key::Enter, KeyModifiers::None);
    rule.host().key_up(Key::Enter, KeyModifiers::None);
    rule.wait_for_idle();
    assert!(texts() == ["hızlı"] && typed().is_empty(), "{:?} {:?}", texts(), typed());
    // Chips set from code; the label stays up over them.
    state().set_chips(vec![Chip("a"), Chip("b"), Chip("c")]);
    rule.wait_for_idle();
    assert!(rule.on_node_with_text("b").exists());
    assert_eq!(rule.on_all_nodes_with_content_description("Remove").fetch_semantics_nodes().len(), 3);
}
