//! Compose Unstyled's Disclosure: the C++ Kompoz's test by name (kompoz_tests_more.cpp).

#![allow(non_snake_case)]

#[path = "../../kompoz-foundation/tests/common/mod.rs"]
mod common;

use common::*;
use kompoz_graphics::IntSize;
use kompoz_material3::Text;
use kompoz_runtime::*;
use kompoz_test::KompozTestRule;
use kompoz_ui::input::{Key, KeyModifiers};
use kompoz_ui::semantics::{AccessibilityNode, Role};
use kompoz_ui::*;
use kompoz_unstyled::*;

tests!(disclosure_opens_and_closes_its_content);

fn node(rule: &KompozTestRule, tag: &str) -> AccessibilityNode {
    rule.host()
        .accessibility_tree()
        .into_iter()
        .find(|n| n.test_tag.as_deref() == Some(tag))
        .unwrap_or_else(|| panic!("{tag}"))
}

// The button opens and closes it (a click, Enter); its content is composed while it is open, and gone once it has gone
// out; to accessibility services the button is expanded or collapsed, with the action that changes it.
fn disclosure_opens_and_closes_its_content() {
    let open = mutable_state_of(false);
    let o = open.clone();
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let o2 = o.clone();
            Disclosure(
                o.get(),
                move |v| o2.set(v),
                content = || {
                    DisclosureButton(modifier = Modifier.test_tag("düğme"), content = || Text("Ayrıntılar"));
                    DisclosedContent(content = || Text("Gizli metin"));
                },
            );
        }),
        IntSize::new(400, 800),
    );
    assert!(!rule.on_node_with_text("Gizli metin").exists());
    let button = node(&rule, "düğme");
    assert!(button.role == Some(Role::Button) && button.state_description == "Collapsed");
    assert_eq!(button.custom_actions, ["Expand"]);
    rule.on_node_with_tag("düğme").perform_click();
    rule.wait_for_idle();
    assert!(open.peek() && rule.on_node_with_text("Gizli metin").exists());
    let button = node(&rule, "düğme");
    assert!(button.state_description == "Expanded" && button.custom_actions == ["Collapse"]);
    // (accessibility services' collapse)
    rule.on_node_with_tag("düğme").perform_custom_accessibility_action_with_label("Collapse");
    rule.wait_for_idle();
    assert!(!open.peek() && !rule.on_node_with_text("Gizli metin").exists());
    // The keyboard: Tab to the button, Enter.
    rule.host().key_down(Key::Tab, KeyModifiers::None);
    rule.host().key_up(Key::Tab, KeyModifiers::None);
    rule.host().key_down(Key::Enter, KeyModifiers::None);
    rule.host().key_up(Key::Enter, KeyModifiers::None);
    rule.wait_for_idle();
    assert!(open.peek());
}
