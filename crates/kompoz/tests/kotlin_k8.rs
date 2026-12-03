//! (stage 17 K8) Kotlin K7 left as KompozR's errors or wrote another way (kt/k8_gaps.kt, kt/k8_media_import.kt),
//! run as Kotlin runs it: a data class of an open class whose properties its `init` blocks give their values (after
//! the base's constructor); a nullable compared with a value, the value still usable after; the media player's
//! `RepeatMode` beside the animations' (the prelude's) without a Rust `use`, by its member (`RepeatMode.ALL`) or by
//! the file's import of its package, and `VideoPlayerState`'s companion constants; a String given to the file's own
//! private Rust function taking `&str`.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::media_engine::test_engine::TestEngine;
use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

// (a private function of this file: the Kotlin translated here knows it takes `&str`)
fn shout(text: &str) -> String {
    format!("{}!", text.to_uppercase())
}

kompoz_file!("tests/kt/k8_gaps.kt");

// (a module of its own: the file's import makes its `RepeatMode` the player's, as Kotlin's import does)
mod imported {
    use kompoz::prelude::*;
    kompoz::kompoz_file!("tests/kt/k8_media_import.kt");
}

fn data_class_of_an_open_class() {
    assert_eq!(tiles(), "12 big 4! base of 4, big 4! true 4 small 4 Tile(w=3, h=4)");
}

fn nullable_compared_with_a_value() {
    assert_eq!(compared(Some("a".to_string()), "a", Some("a".to_string())), "true false a true a");
    assert_eq!(compared(None, "b", None), "false true b false b");
}

fn player_repeat_mode_beside_the_animations() {
    TestEngine::with_video().install();
    // (a host: the player's coroutines run on its main dispatcher)
    let _rule = KompozTestRule::new(kompozable_lambda!(|| {}));
    let player = create_video_player_state();
    assert_eq!(repeat_modes(player.clone()), "true ONE 2.0 0.25 true");
    assert_eq!(reversing().repeat_mode, kompoz::animation::RepeatMode::Reverse);
    assert_eq!(imported::cycled(player), "OFF, ALL, ONE");
}

fn strings_lent_to_a_private_function() {
    assert_eq!(lent(3, "x"), "HI 3! AX! X! X! x");
}

fn classes_are_named_as_kotlin_names_them() {
    assert_eq!(simple_names(), "Plain Single Tile Plain Single");
}

tests!(
    data_class_of_an_open_class,
    nullable_compared_with_a_value,
    player_repeat_mode_beside_the_animations,
    strings_lent_to_a_private_function,
    classes_are_named_as_kotlin_names_them,
);
