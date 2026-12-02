//! The getting-started part: the first app, in Kotlin's syntax and in Rust, counts its clicks. Its programs
//! (examples/hello_kotlin.rs, examples/hello_rust.rs) are built by `cargo test` as the crate's examples.

#![allow(non_snake_case)]

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

mod kotlin {
    use kompoz::prelude::*;
    kompoz_file!("kt/getting_started/app.kt");
}

#[path = "../rs/getting_started/app.rs"]
mod rust;

fn counts_clicks(app: impl Content + 'static) {
    let rule = KompozTestRule::new(app);
    rule.on_node_with_text("Hello, KompozR!").assert_exists();
    rule.on_node_with_text("Clicked 0 times").assert_exists();
    rule.on_node_with_text("Click me").perform_click();
    rule.on_node_with_text("Clicked 1 times").assert_exists();
    assert!(rule.drawn_texts().iter().any(|t| t == "Click me"), "the button is drawn");
}

fn app_kotlin() {
    counts_clicks(kotlin::App);
}

fn app_rust() {
    counts_clicks(rust::App);
}

/// The app's id the programs give their App: Cargo.toml's `[package.metadata.kompoz] id`.
fn app_id() {
    assert_eq!(kompoz::app_id!(), "org.example.hello");
}

guide_examples::checks!(app_kotlin, app_rust, app_id);
