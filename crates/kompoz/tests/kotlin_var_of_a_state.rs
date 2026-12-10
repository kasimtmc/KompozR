//! (stage 18) A Kotlin `var` holding a state (`var s = remember { mutableStateOf(0) }`, not `by`) is the state
//! object, read and set through `.value`: the Rust syntax's state variables (`let mut count = remember(…)`) are the
//! Rust syntax's only, so the `let mut` the Kotlin syntax makes of that `var` stays a binding of the handle.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::prelude::*;
use kompoz::test::KompozTestRule;

kompoz! {
    @Kompozable
    fun VarOfAState() {
        var s = remember { mutableStateOf(0) }
        var other = remember { mutableStateOf(10) }
        Text("s ${s.value} other ${other.value}")
        Button(onClick = {
            s.value = s.value + 1
            other = s
        }) { Text("Artır") }
    }
}

fn a_var_of_a_state_is_the_state() {
    let rule = KompozTestRule::new(VarOfAState);
    rule.wait_for_idle();
    rule.on_node_with_text("s 0 other 10").assert_exists();
    rule.on_node_with_text("Artır").perform_click();
    rule.wait_for_idle();
    rule.on_node_with_text("s 1 other 10").assert_exists();
}

fn main() {
    common::run(&[("a_var_of_a_state_is_the_state", a_var_of_a_state_is_the_state)]);
}
