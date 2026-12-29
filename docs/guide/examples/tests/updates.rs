//! The updates part: the app's updater made from its manifest's `[package.metadata.kompoz.updates]` (this crate's:
//! `appUpdates()` in Kotlin, `app_updates!()` in Rust), the Settings screen with the ready-made card, and a card of
//! the app's own on the same holder; each in Kotlin's syntax and in Rust, composed headless. The copy is told it is
//! a store's (`KOMPOZ_UPDATE_KIND`), so its updater never checks by itself: no network in a test.

#![allow(non_snake_case)]

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

mod kotlin {
    use kompoz::prelude::*;
    kompoz_file!("kr/updates/settings.kr");
    kompoz_file!("kr/updates/own_card.kr");
}

#[path = "../rs/updates/own_card.rs"]
mod own_card;
#[path = "../rs/updates/settings.rs"]
mod settings;

/// The manifest's table as the updater reads it: this crate's name ("Hello") and version.
fn config_checked(manager: &AppUpdateManager) {
    let config = manager.config();
    assert_eq!(config.repository, "kasimtmc/KompozR");
    assert_eq!((config.app_name.as_str(), config.package.as_str()), ("Hello", "guide-examples"));
    assert_eq!(config.current_version, env!("CARGO_PKG_VERSION"));
    assert_eq!(manager.install_kind(), InstallKind::Store("guide".into()));
}

fn settings_screen(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.wait_for_idle();
    rule.on_node_with_text("Settings").assert_exists();
    rule.on_node_with_text(&format!("Hello {}", env!("CARGO_PKG_VERSION"))).assert_exists();
    rule.on_node_with_text("Check for updates automatically").assert_exists();
}

fn settings_kotlin() {
    let manager = kotlin::app_update_manager();
    config_checked(&manager);
    settings_screen(kompozable_lambda!(move || kotlin::SettingsScreen(manager.clone())));
}

fn settings_rust() {
    let manager = settings::app_update_manager();
    config_checked(&manager);
    settings_screen(kompozable_lambda!(move || settings::SettingsScreen(manager.clone())));
}

fn own_card(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.wait_for_idle();
    rule.on_node_with_text(&format!("Hello {}", env!("CARGO_PKG_VERSION"))).assert_exists();
    // (nothing checked yet: Check)
    rule.on_node_with_text("Check").assert_exists();
}

fn own_card_kotlin() {
    let manager = settings::app_update_manager();
    own_card(kompozable_lambda!(move || {
        KompozitionLocalProvider(&[LocalAppUpdateManager.provides(manager.clone())], || kotlin::UpdatesRow(false))
    }));
}

fn own_card_rust() {
    let manager = settings::app_update_manager();
    own_card(kompozable_lambda!(move || {
        KompozitionLocalProvider(&[LocalAppUpdateManager.provides(manager.clone())], || own_card::UpdatesRow(false))
    }));
}

fn main() {
    // (a store's copy: the updater's automatic checks off, its card's install the store's)
    // SAFETY: set before any thread of the test runs.
    unsafe { std::env::set_var("KOMPOZ_UPDATE_KIND", "store:guide") };
    guide_examples::run(&[
        ("settings_kotlin", settings_kotlin),
        ("settings_rust", settings_rust),
        ("own_card_kotlin", own_card_kotlin),
        ("own_card_rust", own_card_rust),
    ]);
}
