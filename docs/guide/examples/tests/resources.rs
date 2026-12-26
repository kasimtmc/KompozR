//! The resources part: kompozResources/' strings (in the UI's language, formatted, plurals) and a vector drawable,
//! read through `Res` in Kotlin's syntax and in Rust, composed headless in English and in Turkish.

#![allow(non_snake_case)]

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;
use kompoz::ui::strings::{LocalStrings, Strings};

// (what an app's lib.rs or main.rs says: its resources' directory)
kompoz_resources!();

mod kotlin {
    use super::Res;
    use kompoz::prelude::*;
    kompoz_file!("kr/resources/greeting.kr");
}

mod kotlin_dates {
    use kompoz::prelude::*;
    kompoz_file!("kr/resources/dates.kr");
}

#[path = "../rs/resources/greeting.rs"]
mod greeting;

#[path = "../rs/resources/dates.rs"]
mod dates;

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

/// The file row (the Kotlin one or the Rust one) in the UI's language `locale`, the system's zone UTC, its clock
/// `hour_24`: its time written and told relative to five minutes later.
fn file_row(locale: &str, hour_24: bool, kotlin: bool) -> KompozTestRule {
    kompoz::runtime::environment::set_system_time_zone(Some("UTC".into()));
    kompoz::runtime::environment::set_system_24_hour_format(Some(hour_24));
    let strings = Strings { locale: locale.to_string(), ..Strings::english() };
    // 2026-12-26 05:21 UTC
    let (modified, now) = (1_798_262_460_000, 1_798_262_760_000);
    KompozTestRule::new(kompozable_lambda!(move || {
        KompozitionLocalProvider(&[LocalStrings.provides(strings.clone())], move || {
            if kotlin {
                kotlin_dates::FileRow("notes.txt".to_string(), modified, now);
            } else {
                dates::FileRow("notes.txt".to_string(), modified, now);
            }
        });
    }))
}

fn writes_dates(kotlin: bool) {
    let rule = file_row("en-US", false, kotlin);
    rule.on_node_with_text("Dec 26, 2026, 5:21\u{202f}AM").assert_exists();
    rule.on_node_with_text("5 minutes ago").assert_exists();
    let rule = file_row("tr", true, kotlin);
    rule.on_node_with_text("26 Ara 2026 05:21").assert_exists();
    rule.on_node_with_text("5 dakika önce").assert_exists();
    kompoz::runtime::environment::set_system_24_hour_format(None);
    kompoz::runtime::environment::set_system_time_zone(None);
}

fn dates_kotlin() {
    writes_dates(true);
}
fn dates_rust() {
    writes_dates(false);
}

guide_examples::checks!(resources_kotlin, resources_rust, dates_kotlin, dates_rust);
