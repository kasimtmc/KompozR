//! The testing part: the same UI and its test written in Kotlin's syntax (kr/testing/likes.kr) and in Rust
//! (rs/testing/likes.rs), each test run here as a crate's test runs it.

#![allow(non_snake_case)]

mod kotlin {
    use kompoz::prelude::*;
    // (Kotlin's imports aren't translated: the module brings in what the file calls of `kompoz::test`)
    use kompoz::test::create_kompoz_rule;
    kompoz_file!("kr/testing/likes.kr");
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
