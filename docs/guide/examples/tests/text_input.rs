//! The text-and-input part: styled text (spans, one line with an ellipsis), a text that changes smoothly
//! (SmoothText), a text field, keys read without a field and a text input session of its own; each in Kotlin's
//! syntax and in Rust, composed headless, typed into.

#![allow(non_snake_case)]

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

mod kotlin {
    use kompoz::prelude::*;
    kompoz_file!("kr/text_input/styled.kr");
    kompoz_file!("kr/text_input/field.kr");
    kompoz_file!("kr/text_input/smooth.kr");
    kompoz_file!("kr/text_input/keys.kr");
    kompoz_file!("kr/text_input/console.kr");
}

#[path = "../rs/text_input/console.rs"]
mod console;
#[path = "../rs/text_input/field.rs"]
mod field;
#[path = "../rs/text_input/keys.rs"]
mod keys;
#[path = "../rs/text_input/smooth.rs"]
mod smooth;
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
    // (an edit that would make it longer than 20 characters refused whole, as Compose's maxLength does)
    rule.on_node_with_text("Grace").perform_text_input(" Brewster Murray Hopper");
    rule.on_node_with_text("5 / 20").assert_exists();
    rule.on_node_with_text("Hello, Grace").assert_exists();
    rule.on_node_with_text("Grace").perform_text_input(" Hopper");
    rule.on_node_with_text("12 / 20").assert_exists();
    rule.on_node_with_text("Hello, Grace Hopper").assert_exists();
}

fn field_kotlin() {
    name_field(kompozable_lambda!(|| MaterialTheme(content = || kotlin::NameField())));
}
fn field_rust() {
    name_field(kompozable_lambda!(|| MaterialTheme(content = || field::NameField())));
}

const SLOW: &str = "Sent 3 of 10 · the connection is slow, this may take a while";

fn sync_status(status: impl Fn(MutableState<i32>, MutableState<bool>) -> KompozTestRule) {
    let (sent, slow) = (mutable_state_of(3), mutable_state_of(false));
    let rule = status(sent.clone(), slow.clone());
    rule.on_node_with_text("Sent 3 of 10").assert_exists();
    // (the text below it: where it is shows the status's height)
    let below = |rule: &KompozTestRule| rule.on_node_with_text("Syncing").get_unclipped_bounds_in_root().top;
    let before = below(&rule);
    // (the clock by hand: the check on the way sees the text gliding)
    rule.main_clock().set_auto_advance(false);
    slow.set(true);
    rule.advance_time_by(64);
    rule.on_node_with_text(SLOW).assert_exists();
    let on_the_way = below(&rule);
    assert!(on_the_way > before, "{on_the_way} after {before}");
    rule.main_clock().set_auto_advance(true);
    rule.wait_for_idle();
    let after = below(&rule);
    assert!(after > on_the_way, "{after} after {on_the_way}");
    sent.set(10);
    rule.on_node_with_text("Done").assert_exists();
}

fn smooth_kotlin() {
    sync_status(|n, s| KompozTestRule::new(kompozable_lambda!(move || kotlin::SyncStatus(n.get(), 10, s.get()))));
}
fn smooth_rust() {
    sync_status(|n, s| KompozTestRule::new(kompozable_lambda!(move || smooth::SyncStatus(n.get(), 10, s.get()))));
}

// Keys typed into the focused box: their characters kept, Backspace takes one back, Shift types nothing itself.
fn key_pad(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("Typed: ").assert_exists();
    rule.on_root().perform_key_input(|k| {
        k.press_key(Key::H);
        k.press_key(Key::I);
        k.with_key_down(Key::ShiftLeft, |k| k.press_key(Key::One));
        k.press_key(Key::X);
        k.press_key(Key::Backspace);
    });
    rule.on_node_with_text("Typed: hi!").assert_exists();
}

fn keys_kotlin() {
    key_pad(kompozable_lambda!(|| kotlin::KeyPad()));
}
fn keys_rust() {
    key_pad(kompozable_lambda!(|| keys::KeyPad()));
}

// The input method's text arrives through the session, with no text field: composing shown, then committed.
fn console(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    let host = rule.host();
    assert!(host.set_composing_text("ni", 1), "a session takes the composition");
    rule.wait_for_idle();
    rule.on_node_with_text("> ni").assert_exists();
    assert!(host.text_input("你"));
    rule.wait_for_idle();
    rule.on_node_with_text("> 你").assert_exists();
    assert!(host.text_input("好"));
    rule.wait_for_idle();
    rule.on_node_with_text("> 你好").assert_exists();
}

fn console_kotlin() {
    console(kompozable_lambda!(|| kotlin::Console()));
}
fn console_rust() {
    console(kompozable_lambda!(|| console::Console()));
}

guide_examples::checks!(
    styled_kotlin,
    styled_rust,
    smooth_kotlin,
    smooth_rust,
    field_kotlin,
    field_rust,
    keys_kotlin,
    keys_rust,
    console_kotlin,
    console_rust
);
