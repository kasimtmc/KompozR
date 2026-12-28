//! (stage 20) A third party's library in Kotlin's syntax: the app's `.kr` files import example-charts' names by the
//! library's own Kotlin package (`com.example.charts`; its axis module's by `com.example.charts.axis`), declared in
//! the library's index fragment — a composable, a class with its constructor and method, a function —, and a name
//! Material 3 has too (`Badge`) means the library's where the file imports it, Material 3's where it doesn't.

#![allow(non_snake_case)]

use charts_app::badges::TwoChartBadges;
use charts_app::{ChartScreenOfThree, screen_step, screen_style};
use kompoz::runtime::set_ui_thread;
use kompoz::test::KompozTestRule;

/// The library's class and function, called from the Kotlin: the types are the library's own.
fn the_librarys_class_and_function() {
    let style: example_charts::ChartStyle = screen_style();
    assert_eq!(style.stroke, 3.5);
    assert_eq!(style.axis, example_charts::axis::AxisStyle { ticks: 3, labels: false });
    assert_eq!(screen_step(vec![0.0_f32, 10.0]), example_charts::nice_step(10.0));
    assert_eq!(screen_step(vec![0.0_f32, 10.0]), 2.0);
}

/// The library's composable composed from the Kotlin, with named arguments and defaults; Material 3's `Badge`
/// beside it.
fn the_librarys_composable() {
    let rule = KompozTestRule::new(ChartScreenOfThree);
    rule.on_node_with_text("Sales: 3 points, step 2, stroke 3.5, 3 ticks, bare").assert_exists();
    rule.on_node_with_text(": 2 points, step 0.2, stroke 2, 5 ticks, labelled").assert_exists();
    rule.on_node_with_tag("plain").assert_exists();
    // (Material 3's badge: its content is the app's text, not the library's "chart badge")
    rule.on_node_with_text("3").assert_exists();
    rule.on_node_with_text("chart badge 3").assert_does_not_exist();
    rule.on_node_with_text("step 2.0").perform_click();
    rule.on_node_with_text("Sales: 4 points, step 20, stroke 3.5, 3 ticks, bare").assert_exists();
    rule.on_node_with_text("step 20.0").assert_exists();
}

/// A name Material 3 has too is the library's by the file's import; a wildcard import of the library's package.
fn a_shared_name_by_its_import() {
    let rule = KompozTestRule::new(TwoChartBadges);
    rule.on_node_with_text("chart badge 1").assert_exists();
    rule.on_node_with_text("chart badge 7").assert_exists();
    rule.on_node_with_text("Starred: 2 points, step 2, stroke 2, 5 ticks, labelled").assert_exists();
}

fn main() {
    set_ui_thread();
    kompoz_test_runner::run(&[
        ("the_librarys_class_and_function", the_librarys_class_and_function as fn()),
        ("the_librarys_composable", the_librarys_composable),
        ("a_shared_name_by_its_import", a_shared_name_by_its_import),
    ]);
}
