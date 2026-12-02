//! The tools part: previews in Kotlin's syntax (`@Preview`) and in Rust (`#[preview]`), registered in the program
//! (what `cargo xtask preview` and the editors list) with their parameters, and each composed headless.

#![allow(non_snake_case)]

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

mod kotlin {
    use kompoz::prelude::*;
    kompoz_file!("kt/tools/preview.kt");
}

#[path = "../rs/tools/preview.rs"]
mod preview;

fn registered(module: &str, few: impl Content + 'static, many: impl Content + 'static) {
    let mut entries: Vec<_> = kompoz::preview::previews().into_iter().filter(|p| p.module.ends_with(module)).collect();
    // (by name: a .kt file's previews all have the line of its kompoz_file!)
    entries.sort_by_key(|p| p.function);
    let names: Vec<_> = entries.iter().map(|p| (p.function, p.name)).collect();
    assert_eq!(
        names,
        [
            ("BadgePreview", "Few"),
            ("CountsPreview", ""),
            ("CountsPreview", ""),
            ("CountsPreview", ""),
            ("ManyBadgePreview", "Many")
        ],
        "{module}"
    );
    assert!(entries[0].show_background);
    assert_eq!((entries[4].width_dp, entries[4].locale), (120, "tr"));
    KompozTestRule::new(few).on_node_with_text("3").assert_exists();
    KompozTestRule::new(many).on_node_with_text("99+").assert_exists();
    // A provider's values: a preview each, composed with its value.
    let counts: Vec<String> = entries[1..4].iter().map(|p| p.display_name()).collect();
    assert_eq!(counts, ["CountsPreview (count 0)", "CountsPreview (count 1)", "CountsPreview (count 2)"]);
    let third = entries[3];
    KompozTestRule::new(kompozable_lambda!(move || third.compose())).on_node_with_text("99+").assert_exists();
}

fn tools_kotlin() {
    registered("kotlin", kotlin::BadgePreview, kotlin::ManyBadgePreview);
}
fn tools_rust() {
    registered("preview", preview::BadgePreview, preview::ManyBadgePreview);
}

guide_examples::checks!(tools_kotlin, tools_rust);
