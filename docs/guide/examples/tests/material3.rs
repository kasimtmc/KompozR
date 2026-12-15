//! The Material 3 part: a Scaffold with its bars, a floating action button and a snackbar; a theme of the app's
//! own, light and dark; KompozR's own motion components (an animated bar and dots, a sun thumb, a marked track); each
//! in Kotlin's syntax and in Rust, composed headless.

#![allow(non_snake_case)]

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

mod kotlin {
    use kompoz::prelude::*;
    kompoz_file!("kt/material3/scaffold.kt");
    kompoz_file!("kt/material3/theme.kt");
    kompoz_file!("kt/material3/motion.kt");
}

#[path = "../rs/material3/motion.rs"]
mod motion;
#[path = "../rs/material3/scaffold.rs"]
mod scaffold;
#[path = "../rs/material3/theme.rs"]
mod theme;

fn notes(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("Notes").assert_exists();
    rule.on_node_with_text("No notes yet").assert_exists();
    rule.on_node_with_content_description("Add a note").perform_click();
    rule.on_node_with_text("Note 1").assert_exists();
    rule.on_node_with_text("Note added").assert_exists();
    rule.on_node_with_text("No notes yet").assert_does_not_exist();
    // (the content below the top bar: the Scaffold's padding)
    let bar = rule.on_node_with_text("Notes").get_unclipped_bounds_in_root();
    assert!(rule.on_node_with_text("Note 1").get_unclipped_bounds_in_root().top > bar.bottom);
}

fn scaffold_kotlin() {
    notes(kompozable_lambda!(|| MaterialTheme(content = || kotlin::NotesScreen())));
}
fn scaffold_rust() {
    notes(kompozable_lambda!(|| MaterialTheme(content = || scaffold::NotesScreen())));
}

fn themed(content: impl Content + Clone + 'static) {
    let rule = KompozTestRule::new(content);
    let canvas = rule.draw();
    let welcome = canvas.texts.iter().position(|t| t == "Welcome").unwrap();
    assert_eq!(canvas.colors[welcome], Color(0xFF00629D_i64));
    assert_eq!(canvas.text_styles[welcome].font_size, 24.0);
    rule.host().set_system_dark_theme(true);
    rule.wait_for_idle();
    let canvas = rule.draw();
    let welcome = canvas.texts.iter().position(|t| t == "Welcome").unwrap();
    assert_eq!(canvas.colors[welcome], Color(0xFF9BCBFF_i64));
}

fn theme_kotlin() {
    themed(kotlin::ThemedButton);
}
fn theme_rust() {
    themed(theme::ThemedButton);
}

fn upload(content: impl Content + 'static) {
    use kompoz::ui::semantics::ProgressBarRangeInfo;
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("Uploading").assert_exists();
    // The bar tells its progress, the dots an indeterminate one (the slider its value).
    let bars: Vec<_> = rule
        .on_root()
        .fetch_semantics_node()
        .subtree()
        .into_iter()
        .filter_map(|n| n.config().get(kompoz::ui::semantics::SemanticsProperties::ProgressBarRangeInfo))
        .collect();
    assert!(bars.contains(&ProgressBarRangeInfo::new(0.5, 0.0..=1.0, 0)), "{bars:?}");
    assert!(bars.contains(&ProgressBarRangeInfo::Indeterminate), "{bars:?}");
}

fn motion_kotlin() {
    upload(kompozable_lambda!(|| MaterialTheme(content = || kotlin::UploadScreen(0.5))));
}
fn motion_rust() {
    upload(kompozable_lambda!(|| MaterialTheme(content = || motion::UploadScreen(0.5))));
}

guide_examples::checks!(scaffold_kotlin, scaffold_rust, theme_kotlin, theme_rust, motion_kotlin, motion_rust);
