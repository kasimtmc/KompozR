//! The accessibility part: a heading, a row toggled as one switch, an icon button described; each in Kotlin's syntax
//! and in Rust, its semantics tree (what screen readers read) checked.

#![allow(non_snake_case)]

use kompoz::prelude::*;
use kompoz::test::{KompozTestRule, is_heading};

mod kotlin {
    use kompoz::prelude::*;
    kompoz_file!("kt/accessibility/settings.kt");
}

#[path = "../rs/accessibility/settings.rs"]
mod settings;

fn described(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.on_node(is_heading()).assert_text_equals(&["Network"]);
    // (the row merges its children: one node of the label, its on/off state and its click)
    let row = rule.on_node_with_text("Wi-Fi");
    row.assert_is_on().assert_has_click_action();
    row.perform_click();
    rule.on_node_with_text("Wi-Fi").assert_is_off();
    rule.on_node_with_content_description("Scan again").assert_has_click_action();
}

fn settings_kotlin() {
    described(kompozable_lambda!(|| MaterialTheme(content = || kotlin::WifiSettings())));
}
fn settings_rust() {
    described(kompozable_lambda!(|| MaterialTheme(content = || settings::WifiSettings())));
}

guide_examples::checks!(settings_kotlin, settings_rust);
