//! The navigation, lifecycle and ViewModel part: a NavHost of typed routes, going forward with an argument and back;
//! a ViewModel's state flow collected by its screen; each in Kotlin's syntax and in Rust, composed headless.

#![allow(non_snake_case)]

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

mod kotlin {
    use kompoz::prelude::*;
    kompoz_file!("kt/navigation/routes.kt");
    kompoz_file!("kt/navigation/viewmodel.kt");
}

#[path = "../rs/navigation/routes.rs"]
mod routes;
#[path = "../rs/navigation/viewmodel.rs"]
mod viewmodel;

fn navigates(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("Open profile 7").perform_click();
    rule.on_node_with_text("Profile 7").assert_exists();
    rule.on_node_with_text("Open profile 7").assert_does_not_exist();
    rule.on_node_with_text("Back").perform_click();
    rule.on_node_with_text("Open profile 7").assert_exists();
}

fn routes_kotlin() {
    navigates(kompozable_lambda!(|| MaterialTheme(content = || kotlin::AppNavigation())));
}
fn routes_rust() {
    navigates(kompozable_lambda!(|| MaterialTheme(content = || routes::AppNavigation())));
}

fn cart(content: impl Content + 'static) {
    let rule = KompozTestRule::new(content);
    rule.on_node_with_text("0 in the cart").assert_exists();
    rule.on_node_with_text("Add an apple").perform_click();
    rule.on_node_with_text("Add an apple").perform_click();
    rule.on_node_with_text("2 in the cart").assert_exists();
}

fn viewmodel_kotlin() {
    cart(kompozable_lambda!(|| kotlin::CartScreen(kompoz::lifecycle::view_model())));
}
fn viewmodel_rust() {
    cart(viewmodel::CartScreen);
}

guide_examples::checks!(routes_kotlin, routes_rust, viewmodel_kotlin, viewmodel_rust);
