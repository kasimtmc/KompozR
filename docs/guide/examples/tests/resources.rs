//! The resources part: composeResources/' strings (in the UI's language, formatted, plurals) and a vector drawable,
//! read through `Res` in Kotlin's syntax and in Rust, composed headless in English and in Turkish.

#![allow(non_snake_case)]

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;
use kompoz::ui::strings::{LocalStrings, Strings};

// (what an app's lib.rs or main.rs says: its resources' directory)
compose_resources!();

mod kotlin {
    use super::Res;
    use kompoz::prelude::*;
    kompoz_file!("kt/resources/greeting.kt");
}

#[path = "../rs/resources/greeting.rs"]
mod greeting;

/// The inbox (the Kotlin one or the Rust one) in the UI's language `locale`.
fn inbox(locale: &str, kotlin: bool) -> KompozTestRule {
    let strings = Strings { locale: locale.to_string(), ..Strings::english() };
    KompozTestRule::new(kompozable_lambda!(move || {
        KompozitionLocalProvider(&[LocalStrings.provides(strings.clone())], move || {
            if kotlin {
                kotlin::Inbox("Ada".to_string(), 3);
            } else {
                greeting::Inbox("Ada".to_string(), 3);
            }
        });
    }))
}

fn reads(kotlin: bool) {
    let rule = inbox("en-US", kotlin);
    rule.on_node_with_text("Welcome, Ada!").assert_exists();
    rule.on_node_with_text("3 new messages").assert_exists();
    let logo = rule.on_node_with_content_description("Mailbox").get_unclipped_bounds_in_root();
    assert_eq!((logo.width(), logo.height()), (32.0, 32.0));
    let rule = inbox("tr", kotlin);
    rule.on_node_with_text("Hoş geldin, Ada!").assert_exists();
    rule.on_node_with_text("3 yeni ileti").assert_exists();
    rule.on_node_with_content_description("Posta Kutusu").assert_exists();
}

fn resources_kotlin() {
    reads(true);
}
fn resources_rust() {
    reads(false);
}

guide_examples::checks!(resources_kotlin, resources_rust);
