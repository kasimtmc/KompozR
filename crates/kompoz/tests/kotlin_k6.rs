//! (stage 16 K6) Kotlin the guide and the macro packages found the generator refusing (kt/k6_gaps.kt), run as Kotlin
//! runs it: a lambda an API may call again using the method's parameter; a sealed interface's nested `object Open`;
//! an extension whose parameter is named as the receiver's member it calls; `when`/`if` of different cases typed as
//! their sealed interface; a composable lambda or function reference where the API takes `impl Content`
//! (`setContent`); object expressions and local classes of the type parameters around them, and of a class's
//! object; `ViewModelStore()`; `is`/`as?`/`when` of a case the API has as an enum's variant (`DragData.Text`).

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use kompoz::test::create_compose_rule;

kompoz_file!("tests/kt/k6_gaps.kt");

fn lambdas_use_the_methods_parameters() {
    assert_eq!(cart_items(), vec!["apple".to_string(), "pear".to_string()]);
}

fn sealed_interfaces_nest_objects_of_any_name() {
    assert_eq!(visible_titles(0), vec!["Write the guide", "Translate it", "Check the guide"]);
    assert_eq!(visible_titles(1), vec!["Translate it", "Check the guide"]);
    assert_eq!(visible_titles(2), vec!["Write the guide", "Check the guide"]);
}

fn branches_of_different_cases_are_the_interface() {
    assert_eq!(when_typed(0), "all, all, open, all, open, all");
    assert_eq!(when_typed(1), "open, search b, all, all, search c, open");
    assert_eq!(when_typed(2), "search a, search b, all, all, search c, open");
}

fn content_lambdas_and_references_compose() {
    likes_are_counted();
    assert!(likes_by_reference());
}

fn objects_and_local_classes_take_the_type_parameters_around() {
    assert_eq!(generics(), "a 3 h 4.5 7 pear [1, 2] own unrelated");
}

fn api_enum_variants_are_cases() {
    assert_eq!(drag_kinds(), "text plum true true text/plain");
}

fn view_model_stores_are_made() {
    assert_eq!(store_keys(), 1);
}

tests!(
    lambdas_use_the_methods_parameters,
    sealed_interfaces_nest_objects_of_any_name,
    branches_of_different_cases_are_the_interface,
    content_lambdas_and_references_compose,
    objects_and_local_classes_take_the_type_parameters_around,
    api_enum_variants_are_cases,
    view_model_stores_are_made,
);
