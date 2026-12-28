//! The getting-started part: the first app, in Kotlin's syntax and in Rust, counts its clicks; names brought in by
//! their library, submodule, item or module path, and a type the prelude doesn't have named by its path. Its programs
//! (examples/hello_kotlin.rs, examples/hello_rust.rs) are built by `cargo test` as the crate's examples.

#![allow(non_snake_case)]

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;
use kompoz::ui::platform::PlatformCallbacks;
use std::cell::RefCell;
use std::rc::Rc;

mod kotlin {
    use kompoz::prelude::*;
    kompoz_file!("kr/getting_started/app.kr");
    kompoz_file!("kr/getting_started/names.kr");
    kompoz_file!("kr/getting_started/outside.kr");
}

#[path = "../rs/getting_started/app.rs"]
mod rust;

#[path = "../rs/getting_started/names.rs"]
mod names;

#[path = "../rs/getting_started/outside.rs"]
mod outside;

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

/// The names brought in one by one: the pull-to-refresh box, the lazy column and the carousel compose.
fn shows_the_shelf(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("Shelf").assert_exists();
    rule.on_node_with_text("Dune").assert_exists();
}

fn names_kotlin() {
    shows_the_shelf(kotlin::Shelf);
}

fn names_rust() {
    shows_the_shelf(names::Shelf);
}

/// The system's clipboard, as the test gives it: one entry.
#[derive(Default)]
struct Clipboard(RefCell<Option<ClipEntry>>);

impl PlatformCallbacks for Clipboard {
    fn get_clip_entry(&self) -> Option<ClipEntry> {
        self.0.borrow().clone()
    }
    fn set_clip_entry(&self, entry: Option<ClipEntry>) {
        *self.0.borrow_mut() = entry;
    }
}

/// The type outside the prelude, `ClipboardManager`, is the clipboard's: the greeting is copied.
fn copies_the_greeting(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    let system = Rc::new(Clipboard::default());
    rule.host().set_callbacks(system.clone());
    rule.on_node_with_text("Copy the greeting").perform_click();
    rule.wait_for_idle();
    assert_eq!(system.0.borrow().as_ref().and_then(|e| e.read_plain_text()).as_deref(), Some("Hello, Ada!"));
}

fn outside_kotlin() {
    copies_the_greeting(kompozable_lambda!(|| kotlin::CopyGreeting("Ada".to_string())));
}

fn outside_rust() {
    copies_the_greeting(kompozable_lambda!(|| outside::CopyGreeting("Ada".to_string())));
}

/// The app's id the programs give their App: Cargo.toml's `[package.metadata.kompoz] id`.
fn app_id() {
    assert_eq!(kompoz::app_id!(), "org.example.hello");
}

/// (stage 20) The app's icon its manifest declares, embedded: none here (no `icons`, no icons/ folder), so empty.
fn app_icon() {
    assert!(kompoz::app_icon!().is_empty());
}

guide_examples::checks!(app_kotlin, app_rust, names_kotlin, names_rust, outside_kotlin, outside_rust, app_id, app_icon);
