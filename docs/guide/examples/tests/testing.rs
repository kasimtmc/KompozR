//! The testing part: the same UI and its test written in Kotlin's syntax (kt/testing/likes.kt) and in Rust
//! (rs/testing/likes.rs), each test run here as a crate's test runs it.

#![allow(non_snake_case)]

mod kotlin {
    use kompoz::prelude::*;
    // (Kotlin's imports aren't translated: the module brings in what the file calls of `kompoz::test`)
    use kompoz::test::create_compose_rule;
    kompoz_file!("kt/testing/likes.kt");
}

#[path = "../rs/testing/likes.rs"]
mod likes;

fn testing_kotlin() {
    kotlin::likes_are_counted();
}
fn testing_rust() {
    likes::likes_are_counted();
}

guide_examples::checks!(testing_kotlin, testing_rust);
