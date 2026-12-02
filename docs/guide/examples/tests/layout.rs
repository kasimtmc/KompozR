//! The layout part: rows, columns and boxes with weights, a lazy list with keys, a layout of one's own; each in
//! Kotlin's syntax and in Rust, composed headless and measured.

#![allow(non_snake_case)]

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;
use std::cell::RefCell;
use std::rc::Rc;

mod kotlin {
    use kompoz::prelude::*;
    kompoz_file!("kt/layout/profile.kt");
    kompoz_file!("kt/layout/list.kt");
    kompoz_file!("kt/layout/staircase.kt");

    // (the test's side, in Kotlin too: a hundred contacts, the opened one's name handed out)
    kompoz! {
        @Kompozable
        fun ContactListCheck(onOpen: (String) -> Unit) {
            ContactList((0 until 100).map { Contact(it, "Contact $it") }) { onOpen(it.name) }
        }
    }
}

#[path = "../rs/layout/list.rs"]
mod list;
#[path = "../rs/layout/profile.rs"]
mod profile;
#[path = "../rs/layout/staircase.rs"]
mod staircase;

fn profile_row(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("A").assert_exists();
    let name = rule.on_node_with_text("Ada Lovelace").get_unclipped_bounds_in_root();
    let arrow = rule.on_node_with_text("›").get_unclipped_bounds_in_root();
    // (16 dp padding, the 48 dp avatar, 12 dp between: the name starts at 76; the arrow at the end of the row)
    assert_eq!(name.left, 76.0);
    assert_eq!(arrow.right, 400.0 - 16.0);
    assert!(!rule.draw().rect_colors.is_empty(), "the avatar is drawn");
}

fn profile_kotlin() {
    profile_row(kompozable_lambda!(|| MaterialTheme(
        content = || kotlin::ProfileRow("Ada Lovelace".to_string(), "Engineer".to_string())
    )));
}
fn profile_rust() {
    profile_row(kompozable_lambda!(|| MaterialTheme(
        content = || profile::ProfileRow("Ada Lovelace".to_string(), "Engineer".to_string())
    )));
}

fn contact_list(opened: Rc<RefCell<Vec<String>>>, content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("100 contacts").assert_exists();
    rule.on_node_with_text("Contact 3").perform_click();
    assert_eq!(*opened.borrow(), ["Contact 3"]);
    // (lazy: the rows far below the viewport aren't composed)
    rule.on_node_with_text("Contact 99").assert_does_not_exist();
}

fn list_kotlin() {
    let opened = Rc::new(RefCell::new(Vec::new()));
    let o = opened.clone();
    contact_list(
        opened,
        kompozable_lambda!(move || {
            let o = o.clone();
            kotlin::ContactListCheck(move |name: String| o.borrow_mut().push(name));
        }),
    );
}
fn list_rust() {
    let opened = Rc::new(RefCell::new(Vec::new()));
    let o = opened.clone();
    let contacts: Vec<list::Contact> = (0..100).map(|id| list::Contact { id, name: format!("Contact {id}") }).collect();
    contact_list(
        opened,
        kompozable_lambda!(move || {
            let o = o.clone();
            list::ContactList(contacts.clone(), move |c: &list::Contact| o.borrow_mut().push(c.name.clone()));
        }),
    );
}

fn stairs(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    let lefts: Vec<f32> =
        ["one", "two", "three"].iter().map(|t| rule.on_node_with_text(t).get_unclipped_bounds_in_root().left).collect();
    assert_eq!(lefts, [0.0, 20.0, 40.0]);
    let tops: Vec<f32> =
        ["one", "two", "three"].iter().map(|t| rule.on_node_with_text(t).get_unclipped_bounds_in_root().top).collect();
    assert!(tops[0] < tops[1] && tops[1] < tops[2]);
}

fn staircase_kotlin() {
    stairs(kompozable_lambda!(|| kotlin::Staircase(20.dp(), Modifier, || {
        Text("one");
        Text("two");
        Text("three");
    })));
}
fn staircase_rust() {
    stairs(kompozable_lambda!(|| staircase::Staircase(
        20.dp(),
        content = || {
            Text("one");
            Text("two");
            Text("three");
        }
    )));
}

guide_examples::checks!(profile_kotlin, profile_rust, list_kotlin, list_rust, staircase_kotlin, staircase_rust);
