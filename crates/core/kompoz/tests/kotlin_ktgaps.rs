//! (stage 20) Kotlin-syntax gaps the samples found, closed (kr/ktgaps.kr): constructors and anonymous objects of types
//! outside the prelude (`OffsetProvider { … }`, `LazyLayoutPinnedItemList()`, `object : LazyLayoutItemProvider`), a
//! public field of the API's struct read as Kotlin's property (`block.level`, `action.execute()`), Kotlin's precedence
//! of infix calls (`fadeIn() + slideIn() togetherWith fadeOut()`), sets' and maps' `plus` and `minus`, the imported
//! package's `WindowWidthSizeClass`, constructors' overloads by parameter name (`RoundedCornerShape(topStart = …)`).

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;

kompoz_file!("tests/kr/ktgaps.kr");

fn types_outside_the_prelude() {
    assert_eq!(outside(), "2.0 true true 3");
}

fn public_fields_as_properties() {
    assert_eq!(fields(), "1 true true 2 true 2");
}

fn kotlin_s_precedence() {
    assert_eq!(precedence(None), "33 12 true -17 63 true 0.0");
    assert_eq!(precedence(Some(7)), "33 7 true -17 63 true 0.0");
}

fn plus_and_minus_of_sets_and_maps() {
    assert_eq!(collections(), "1,2,3 1,3 1,4 2 5,6 y true 1a,2b,3c 1z,2b,4d 2b 1a,3c");
}

fn the_imported_package_s_size_class() {
    assert_eq!(size_class(), "true false");
}

fn constructors_by_parameter_name() {
    assert_eq!(shapes(), "true true true true true true true true");
}

fn arrangements_by_the_alignment_s_axis() {
    assert_eq!(arrangements(), "4.0.dp 4.0.dp 6.0.dp 2.0.dp 5.0.dp 0.0.dp 0.0.dp 3.0.dp true");
    // (`Arrangement.HorizontalOrVertical` given to a Row and a Column alike)
    let rule = kompoz::test::KompozTestRule::new(kompozable_lambda!(|| BothWays()));
    assert!(!rule.on_all_nodes_with_text("a").fetch_semantics_nodes().is_empty());
    assert!(!rule.on_all_nodes_with_text("b").fetch_semantics_nodes().is_empty());
}

fn nested_types_by_compose_s_names() {
    assert_eq!(nested(), "true true true true true 1 0 2");
}

fn an_indexed_array_field_s_element() {
    assert_eq!(matrix_values(), "1 0 6");
}

fn nested_constructors_give_the_nested_type() {
    assert_eq!(builders(), "abc 1 d xyz abc 1");
}

fn ui_graphics_shadow_s_shadow() {
    assert_eq!(shape_shadows(), "4.0 1.0 2.0 1.0 true");
}

fn int_sign_and_absolute_value() {
    assert_eq!(signs(), "-1 1 0 -1 3 4");
}

fn collections_of_subtypes_where_supertypes_are_taken() {
    assert_eq!(variance(), "a,b 2 c 1");
}

fn an_api_variant_s_fields_after_is() {
    assert_eq!(edit(EditCommand::CommitText { text: "hi".into(), new_cursor_position: 1 }), "hi 1");
    assert_eq!(edit(EditCommand::SetSelection { start: 2, end: 4 }), "2-4");
    assert_eq!(edit(EditCommand::Backspace), "-");
    assert_eq!(committed(EditCommand::CommitText { text: "ok".into(), new_cursor_position: 0 }), "ok");
    assert_eq!(committed(EditCommand::DeleteAll), "");
}

fn a_static_local_with_a_policy_and_a_retained_observer() {
    let rule = kompoz::test::KompozTestRule::new(kompozable_lambda!(|| Retained()));
    rule.wait_for_idle();
    // (retained, then entered: the observer told as Compose tells it; the local's default, then the one provided)
    assert!(!rule.on_all_nodes_with_text("3 re").fetch_semantics_nodes().is_empty());
    assert!(!rule.on_all_nodes_with_text("inner 5").fetch_semantics_nodes().is_empty());
}

fn main() {
    common::run(&[
        ("types_outside_the_prelude", types_outside_the_prelude),
        ("public_fields_as_properties", public_fields_as_properties),
        ("kotlin_s_precedence", kotlin_s_precedence),
        ("plus_and_minus_of_sets_and_maps", plus_and_minus_of_sets_and_maps),
        ("the_imported_package_s_size_class", the_imported_package_s_size_class),
        ("constructors_by_parameter_name", constructors_by_parameter_name),
        ("arrangements_by_the_alignment_s_axis", arrangements_by_the_alignment_s_axis),
        ("nested_types_by_compose_s_names", nested_types_by_compose_s_names),
        ("an_indexed_array_field_s_element", an_indexed_array_field_s_element),
        ("nested_constructors_give_the_nested_type", nested_constructors_give_the_nested_type),
        ("ui_graphics_shadow_s_shadow", ui_graphics_shadow_s_shadow),
        ("int_sign_and_absolute_value", int_sign_and_absolute_value),
        ("collections_of_subtypes_where_supertypes_are_taken", collections_of_subtypes_where_supertypes_are_taken),
        ("an_api_variant_s_fields_after_is", an_api_variant_s_fields_after_is),
        ("a_static_local_with_a_policy_and_a_retained_observer", a_static_local_with_a_policy_and_a_retained_observer),
    ]);
}
