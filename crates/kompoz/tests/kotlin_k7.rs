//! (stage 17 K7) Kotlin the stage 16 packages left as KompozR's errors or wrote another way (kt/k7_gaps.kt), run as
//! Kotlin runs it: object expressions in a generic class's accessors, with generic overrides or member extensions
//! anywhere (a member function, a lambda) using `var`s, local functions and untyped `val`s around them, with inner
//! classes; a local class's `::class.simpleName`; Kotlin's numeric promotion (`Int / Float`, `Long` and `Int`),
//! `Int?.plus(1)`; typed calls as properties' values (`mapOf<Int, Int>()`); `maxLines = if (…) Int.MAX_VALUE else 2`;
//! `with(density) { … }` values.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

kompoz_file!("tests/kt/k7_gaps.kt");

fn objects_in_generic_accessors() {
    assert_eq!(accessor_objects(), "4 pear held 4, last 7");
}

fn generic_overrides_anywhere() {
    // (`count` is the function's: 10 when the object is first used; 2 * 2 + 11 * 100 + 1)
    assert_eq!(mapped_in_member(), "v1105 1206");
    assert_eq!(mapped_in_lambda(), "k5");
    assert_eq!(elsewhere(), "1 22 5 4 8 6 b36");
}

fn member_extensions_share_vars() {
    assert_eq!(shown_with_var(), "#3 n4");
}

fn inner_classes_of_objects() {
    assert_eq!(inner_steps(), "12");
}

fn initializers_give_properties_their_values() {
    assert_eq!(
        deferred_values(),
        "6 k6 [p1, p2, p3] 8 from abcd! 5 11 12 big! true \
         [shape of 3, 3 angles, square, 4 angles, diagonal 1.5]"
    );
}

fn local_classes_are_named() {
    assert_eq!(local_names(), "Local Pair2 Local Pair2(a=1, b=2)");
    assert_eq!(generic_local_name(4), "Wrap");
}

fn numbers_are_promoted() {
    assert_eq!(promoted(3, 2.0), "1.5 6.0 4.5");
    assert_eq!(longs(30), "28 30 false 60 0");
    assert_eq!(offsets(IntOffset::new(3, 4), 2.0), "1.5 8.0");
    assert_eq!(nullable_plus(Some(1)), Some(2));
    assert_eq!(nullable_plus(None), None);
    let once = likes_of(kompoz::kt::KtMap::new(), 2);
    assert_eq!(likes_of(once, 2).get(2), Some(2));
}

fn typed_calls_are_property_values() {
    assert_eq!(tables(), "0 {3=2} {x=2} [liked 3, liked 3]");
}

fn conversions_of_arguments() {
    let out = mutable_state_of(String::new());
    let o = out.clone();
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        Lines(false);
        Densities(o.clone());
    }));
    rule.wait_for_idle();
    rule.on_node_with_tag("lines").assert_exists();
    assert_eq!(out.get(), "4.0 300.0.dp 8.0.dp 300.0");
}

tests!(
    objects_in_generic_accessors,
    generic_overrides_anywhere,
    member_extensions_share_vars,
    inner_classes_of_objects,
    initializers_give_properties_their_values,
    local_classes_are_named,
    numbers_are_promoted,
    typed_calls_are_property_values,
    conversions_of_arguments,
);
