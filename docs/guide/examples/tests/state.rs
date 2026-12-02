//! The composables-and-state part: remembered state, state hoisting with a saveable state, effects and derived
//! state, each in Kotlin's syntax and in Rust.

#![allow(non_snake_case)]

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

mod kotlin {
    use kompoz::prelude::*;
    kompoz_file!("kt/state/counter.kt");
    kompoz_file!("kt/state/hoisting.kt");
    kompoz_file!("kt/state/effects.kt");
}

// (each Rust example a module of its own; the modules' paths from tests/)
#[path = "../rs/state/counter.rs"]
mod counter;
#[path = "../rs/state/effects.rs"]
mod effects;
#[path = "../rs/state/hoisting.rs"]
mod hoisting;

fn counter(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("Count: 0").assert_exists();
    rule.on_node_with_text("Add").perform_click();
    rule.on_node_with_text("Add").perform_click();
    rule.on_node_with_text("Count: 2").assert_exists();
}

fn hoisting(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("1 cups").assert_exists();
    rule.on_node_with_text("+").perform_click();
    rule.on_node_with_text("2 cups").assert_exists();
    for _ in 0..3 {
        rule.on_node_with_text("-").perform_click();
    }
    // (never below zero: the caller's rule)
    rule.on_node_with_text("No coffee").assert_exists();
    rule.on_node_with_text("0").assert_exists();
}

fn stopwatch(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("0 min 0 s").assert_exists();
    rule.on_node_with_text("Start").perform_click();
    rule.main_clock().advance_time_by(61_500);
    rule.on_node_with_text("1 min 1 s").assert_exists();
    rule.on_node_with_text("Stop").perform_click();
    rule.main_clock().advance_time_by(5_000);
    rule.on_node_with_text("1 min 1 s").assert_exists();
}

fn counter_kotlin() {
    counter(kotlin::Counter);
}
fn counter_rust() {
    counter(counter::Counter);
}
fn hoisting_kotlin() {
    hoisting(kotlin::Order);
}
fn hoisting_rust() {
    hoisting(hoisting::Order);
}
fn effects_kotlin() {
    stopwatch(kotlin::Stopwatch);
}
fn effects_rust() {
    stopwatch(effects::Stopwatch);
}

guide_examples::checks!(counter_kotlin, counter_rust, hoisting_kotlin, hoisting_rust, effects_kotlin, effects_rust);
