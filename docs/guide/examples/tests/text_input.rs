//! The text-and-input part: styled text (spans, one line with an ellipsis) and a text field; each in Kotlin's syntax
//! and in Rust, composed headless, typed into.

#![allow(non_snake_case)]

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

mod kotlin {
    use kompoz::prelude::*;
    kompoz_file!("kt/text_input/styled.kt");
    kompoz_file!("kt/text_input/field.kt");
}

#[path = "../rs/text_input/field.rs"]
mod field;
#[path = "../rs/text_input/styled.rs"]
mod styled;

const TITLE: &str = "A very long title that can't fit on one line of two hundred dp";

fn headline(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("Ada wrote").assert_exists();
    let canvas = rule.draw();
    // (the title cut: one line, ending in an ellipsis)
    let title = canvas.texts.iter().find(|t| t.ends_with('…')).expect("the title, cut");
    assert!(title.len() < TITLE.len());
    // (the author's span bold, the rest not)
    assert!(canvas.text_styles.iter().any(|s| s.font_weight == FontWeight::Bold));
    assert!(canvas.text_styles.iter().any(|s| s.font_weight != FontWeight::Bold));
}

fn styled_kotlin() {
    headline(kompozable_lambda!(|| kotlin::Headline("Ada".to_string(), TITLE.to_string())));
}
fn styled_rust() {
    headline(kompozable_lambda!(|| styled::Headline("Ada".to_string(), TITLE.to_string())));
}

fn name_field(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("0 / 20").assert_exists();
    rule.on_node_with_text("Name").perform_text_input("Grace");
    rule.on_node_with_text("5 / 20").assert_exists();
    rule.on_node_with_text("Hello, Grace").assert_exists();
    // (no more than 20 characters kept)
    rule.on_node_with_text("Grace").perform_text_input(" Brewster Murray Hopper");
    rule.on_node_with_text("20 / 20").assert_exists();
}

fn field_kotlin() {
    name_field(kompozable_lambda!(|| MaterialTheme(content = || kotlin::NameField())));
}
fn field_rust() {
    name_field(kompozable_lambda!(|| MaterialTheme(content = || field::NameField())));
}

guide_examples::checks!(styled_kotlin, styled_rust, field_kotlin, field_rust);
