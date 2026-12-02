//! The modifiers part: their order (padding outside and inside a clickable background) and modifiers of one's own
//! (a chain as one, a drawing behind the content); each in Kotlin's syntax and in Rust.

#![allow(non_snake_case)]

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;
use std::cell::Cell;
use std::rc::Rc;

mod kotlin {
    use kompoz::prelude::*;
    kompoz_file!("kt/modifiers/order.kt");
    kompoz_file!("kt/modifiers/custom.kt");
}

#[path = "../rs/modifiers/custom.rs"]
mod custom;
#[path = "../rs/modifiers/order.rs"]
mod order;

fn tag(clicks: Rc<Cell<i32>>, content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    let tag = rule.on_node_with_tag("tag").get_unclipped_bounds_in_root();
    let canvas = rule.draw();
    let background = canvas.rect_colors.iter().position(|c| *c == Color(0xFFE8DEF8_i64)).expect("the background");
    // (the outer padding: the element's colored, clickable part 4 dp in; the inner one: the text 12 dp further)
    assert_eq!((tag.left, tag.top), (4.0, 4.0));
    assert_eq!(canvas.rects[background], tag);
    let text = canvas.texts.iter().position(|t| t == "Kotlin").expect("the label");
    assert_eq!(canvas.baselines[text].x, 16.0);
    rule.on_node_with_text("Kotlin").perform_click();
    assert_eq!(clicks.get(), 1);
}

fn order_kotlin() {
    let clicks = Rc::new(Cell::new(0));
    let c = clicks.clone();
    tag(
        clicks,
        kompozable_lambda!(move || {
            let c = c.clone();
            kotlin::Tag("Kotlin".to_string(), move || c.set(c.get() + 1));
        }),
    );
}
fn order_rust() {
    let clicks = Rc::new(Cell::new(0));
    let c = clicks.clone();
    tag(
        clicks,
        kompozable_lambda!(move || {
            let c = c.clone();
            order::Tag("Kotlin".to_string(), move || c.set(c.get() + 1));
        }),
    );
}

fn note(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    let text = rule.on_node_with_text("Read me").get_unclipped_bounds_in_root();
    assert!(text.left >= 8.0, "inside the outline's padding");
    let canvas = rule.draw();
    assert!(canvas.rect_colors.contains(&Color::Red), "the unread dot is drawn");
}

fn custom_kotlin() {
    note(kompozable_lambda!(|| kotlin::Note("Read me".to_string(), true)));
}
fn custom_rust() {
    note(kompozable_lambda!(|| custom::Note("Read me".to_string(), true)));
}

guide_examples::checks!(order_kotlin, order_rust, custom_kotlin, custom_rust);
