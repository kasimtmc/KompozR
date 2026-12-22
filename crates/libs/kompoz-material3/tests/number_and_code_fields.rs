//! (stage 16 C1) KompozR's own fields in Material's look: NumberField and OutlinedNumberField, the masks
//! (MaskVisualTransformation, MaskOutputTransformation) and OtpField. Compose has none of them.

#![allow(non_snake_case, non_upper_case_globals)]
// (Compose's deprecated overloads are tested too: their uses warn since `#[deprecated]` reaches callers)
#![allow(deprecated)]

#[path = "../../../core/kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_foundation::prelude::*;
use kompoz_foundation::text::input::TextFieldCharSequence;
use kompoz_graphics::*;
use kompoz_material3::prelude::*;
use kompoz_runtime::*;
use kompoz_test::KompozTestRule;
use kompoz_text::input::MaskVisualTransformation;
use kompoz_text::{AnnotatedString, TextRange};
use kompoz_ui::input::{Key, KeyModifiers, PointerType};
use kompoz_ui::semantics::{AccessibilityNode, SemanticsAction};
use kompoz_ui::strings::{LocalStrings, Strings};
use kompoz_ui::*;
use std::cell::RefCell;
use std::rc::Rc;

// (Ctrl for the shortcuts on every platform: `default_key_mapping` gives the fields Linux's mapping, macOS too)
tests!(
    default_key_mapping;
    number_field_steps_types_and_keeps_to_its_range,
    number_field_decimals_and_a_held_button,
    mask_visual_transformation_shows_the_text_in_its_places,
    otp_field_takes_a_code_in_boxes,
);

fn viewport() -> IntSize {
    IntSize::new(400, 800)
}

/// The (only) editable node's text, as accessibility services read it.
fn field_text(rule: &KompozTestRule) -> String {
    rule.host().accessibility_tree().into_iter().find(|n| n.editable).map_or("?".into(), |n| n.value)
}

fn node(rule: &KompozTestRule, tag: &str) -> AccessibilityNode {
    rule.host()
        .accessibility_tree()
        .into_iter()
        .find(|n| n.test_tag.as_deref() == Some(tag))
        .unwrap_or_else(|| panic!("{tag}"))
}

fn key(rule: &KompozTestRule, key: Key) {
    rule.host().key_down(key, KeyModifiers::None);
    rule.host().key_up(key, KeyModifiers::None);
    rule.wait_for_idle();
}

// An Int's field: − and + step it within its range (and stop at the ends), typing is digits only, the text typed
// becomes the value as Enter is pressed (kept in the range), Up/Down and Page Up/Page Down step it from the keyboard,
// and accessibility services see the range and set it.
fn number_field_steps_types_and_keeps_to_its_range() {
    let count = mutable_state_of(5);
    let told = Rc::new(RefCell::new(0));
    let (c, t) = (count.clone(), told.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let (c2, t) = (c.clone(), t.clone());
            NumberField(
                c.get(),
                move |v: i32| {
                    *t.borrow_mut() += 1;
                    c2.set(v);
                },
                modifier = Modifier.test_tag("n"),
                value_range = 0..=10,
                label = Some(Rc::new(|_: &dyn TextFieldLabelScope| Text("Adet")) as TextFieldLabel),
            );
        }),
        viewport(),
    );
    assert_eq!(field_text(&rule), "5");
    rule.on_node_with_content_description("Increase").perform_click();
    assert!(count.peek() == 6 && field_text(&rule) == "6");
    rule.on_node_with_content_description("Decrease").perform_click();
    rule.on_node_with_content_description("Decrease").perform_click();
    assert!(count.peek() == 4 && *told.borrow() == 3);
    // Typed: letters and a separator refused; 12 kept to 10 as Enter makes it the value; + is then disabled.
    rule.on_node_with_tag("n").perform_click();
    rule.host().key_down(Key::A, KeyModifiers::Ctrl);
    rule.host().text_input("1a,2");
    rule.wait_for_idle();
    assert!(field_text(&rule) == "12" && count.peek() == 4); // (not yet the value)
    key(&rule, Key::Enter);
    assert!(count.peek() == 10 && field_text(&rule) == "10", "{} {}", count.peek(), field_text(&rule));
    rule.on_node_with_content_description("Increase").assert_is_not_enabled();
    // The keyboard: Down, Down; Page Down (ten) stops at 0.
    rule.on_node_with_tag("n").perform_click();
    key(&rule, Key::DirectionDown);
    key(&rule, Key::DirectionDown);
    assert_eq!(count.peek(), 8);
    key(&rule, Key::PageDown);
    assert!(count.peek() == 0 && field_text(&rule) == "0");
    // Accessibility: its range and value, set from there (rounded to a whole number).
    let n = node(&rule, "n");
    let range = n.range.expect("a range");
    assert!(*range.range.end() == 10.0 && range.current == 0.0 && n.settable);
    assert!(rule.host().perform_semantics_action(n.id, SemanticsAction::SetProgress(6.6)));
    rule.wait_for_idle();
    assert_eq!(count.peek(), 7);
    // A value set elsewhere is shown (not being edited).
    rule.host().clear_focus(true); // (left)
    count.set(3);
    rule.wait_for_idle();
    assert_eq!(field_text(&rule), "3");
}

// A Double's field in Turkish: the decimal comma (a dot typed becomes one), places as many as the step has, the text
// typed read and rounded as the focus leaves the field; a + held steps on by itself, its release adding none.
fn number_field_decimals_and_a_held_button() {
    let weight = mutable_state_of(2.5f64);
    let w = weight.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let w = w.clone();
            KompozitionLocalProvider(&[LocalStrings.provides(Strings::turkish())], move || {
                let w = w.clone();
                Column(move || {
                    let w2 = w.clone();
                    OutlinedNumberField(
                        w.get(),
                        move |v: f64| w2.set(v),
                        modifier = Modifier.test_tag("w"),
                        value_range = 0.0..=20.0,
                        step = Some(0.5),
                        suffix = Some(Rc::new(|| Text("kg")) as TextFieldSlot),
                    );
                    StringTextField(String::new(), |_: String| {}, modifier = Modifier.test_tag("başka"));
                });
            });
        }),
        viewport(),
    );
    assert_eq!(field_text(&rule), "2,5");
    rule.on_node_with_tag("w").perform_click();
    rule.host().key_down(Key::A, KeyModifiers::Ctrl);
    rule.host().text_input("3.26");
    rule.wait_for_idle();
    let w_text = || node(&rule, "w").value;
    assert_eq!(w_text(), "3,26");
    rule.on_node_with_tag("başka").perform_click(); // the focus goes to another field: read, rounded to one place
    rule.wait_for_idle();
    assert!((weight.peek() - 3.3).abs() < 1e-9 && w_text() == "3,3", "{} {}", weight.peek(), w_text());
    // Held: one step at 400 ms, then one every 60 ms; the release's click adds none. (The buttons are in the field's
    // decoration, which scrolls its text as Compose's BasicTextField's does: a press there is told after Compose's tap
    // indication delay, 100 ms.)
    let plus = rule.on_node_with_content_description("Artır").get_bounds_in_root().center();
    rule.host().pointer_down(plus, -1, 0, PointerType::Touch);
    rule.advance_time_by(100 + 400 + 60 * 4 + 30);
    rule.host().pointer_up(plus, -1, 0);
    rule.wait_for_idle();
    assert!((weight.peek() - (3.3 + 5.0 * 0.5)).abs() < 1e-9, "{}", weight.peek());
    rule.on_node_with_content_description("Artır").perform_click(); // a click: one step
    assert!((weight.peek() - (3.3 + 6.0 * 0.5)).abs() < 1e-9 && w_text() == "6,3");
}

// A mask over a value field: the characters typed in its places, its own parts between them as far as the text goes;
// the caret steps over what it adds. The same as a TextFieldState's output transformation.
fn mask_visual_transformation_shows_the_text_in_its_places() {
    let phone = MaskVisualTransformation("(###) ### ## ##");
    let t = phone.filter(&AnnotatedString::new("5551234567"));
    assert_eq!(t.text.text(), "(555) 123 45 67");
    let m = &t.offset_mapping;
    assert!(
        m.original_to_transformed(0) == 1 && m.original_to_transformed(3) == 6 && m.original_to_transformed(10) == 15
    );
    assert!(
        m.transformed_to_original(0) == 0 && m.transformed_to_original(5) == 3 && m.transformed_to_original(15) == 10
    );
    assert_eq!(phone.filter(&AnnotatedString::new("555")).text.text(), "(555"); // (not past what was typed)
    assert_eq!(phone.filter(&AnnotatedString::new("5551")).text.text(), "(555) 1");
    assert!(phone.filter(&AnnotatedString::new("")).text.text().is_empty());
    // A mask's own parts in UTF-8, and characters beyond its places.
    let iban = MaskVisualTransformation("TR## ####").filter(&AnnotatedString::new("123456789"));
    assert_eq!(iban.text.text(), "TR12 3456789");
    let money = MaskVisualTransformation("₺ ###").filter(&AnnotatedString::new("250"));
    assert!(money.text.text() == "₺ 250" && money.offset_mapping.original_to_transformed(0) == 4);
    // The output transformation of a field's state: the text shown so, the state's text as typed.
    let card_mask = MaskOutputTransformation("#### #### #### ####");
    let mut card = TextFieldBuffer::of(TextFieldCharSequence::new("4111111111111111", TextRange::at(16), None));
    card_mask.transform_output(&mut card);
    assert_eq!(card.as_char_sequence(), "4111 1111 1111 1111");
    let mut part = TextFieldBuffer::of(TextFieldCharSequence::new("41111", TextRange::at(5), None));
    card_mask.transform_output(&mut part);
    assert_eq!(part.as_char_sequence(), "4111 1");
}

// A one-time code: digits only (the rest dropped), as many as there are boxes; onComplete as the last box fills;
// Backspace empties the last; a code pasted fills them at once.
fn otp_field_takes_a_code_in_boxes() {
    let code = mutable_state_of(String::new());
    let completed = Rc::new(RefCell::new(Vec::<String>::new()));
    let (c, done) = (code.clone(), completed.clone());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let (c2, done) = (c.clone(), done.clone());
            OtpField(
                c.get(),
                move |v: String| c2.set(v),
                modifier = Modifier.test_tag("kod"),
                length = 4,
                on_complete = Some(Rc::new(move |v: String| done.borrow_mut().push(v)) as Rc<dyn Fn(String)>),
            );
        }),
        viewport(),
    );
    rule.on_node_with_tag("kod").perform_text_input("1a2");
    assert!(code.peek() == "12" && completed.borrow().is_empty(), "{}", code.peek());
    rule.host().text_input("3");
    rule.host().text_input("4");
    rule.wait_for_idle();
    assert!(code.peek() == "1234" && *completed.borrow() == ["1234"]);
    rule.host().text_input("5"); // full: nothing more
    rule.wait_for_idle();
    assert!(code.peek() == "1234" && completed.borrow().len() == 1);
    key(&rule, Key::Backspace);
    assert_eq!(code.peek(), "123");
    // (a value-based field takes a selection made by a key at its next composition, as Compose's does: then the paste)
    rule.host().key_down(Key::A, KeyModifiers::Ctrl);
    rule.host().key_up(Key::A, KeyModifiers::Ctrl);
    rule.wait_for_idle();
    rule.host().text_input("98-76-54"); // pasted: the digits, as many as fit
    rule.wait_for_idle();
    assert!(
        code.peek() == "9876" && completed.borrow().len() == 2 && completed.borrow()[1] == "9876",
        "{} {:?}",
        code.peek(),
        completed.borrow()
    );
    // The boxes show the characters; accessibility services read the field once, not each box.
    let tree = rule.host().accessibility_tree();
    let editable = tree.iter().filter(|n| n.editable).count();
    let boxes = tree.iter().filter(|n| n.label == "9").count();
    assert!(editable == 1 && boxes == 0 && field_text(&rule) == "9876");
}
