//! The testing part: one Rust test (rs/testing/likes.rs) of the same UI written in Kotlin's syntax and in Rust, run
//! here as a crate's test runs it.

#![allow(non_snake_case)]

mod kotlin {
    use kompoz::prelude::*;
    kompoz_file!("kt/testing/likes.kt");
}

#[path = "../rs/testing/likes.rs"]
mod likes;

fn testing_kotlin() {
    likes::likes_are_counted(kotlin::Likes);
}
fn testing_rust() {
    likes::likes_are_counted(likes::Likes);
}

guide_examples::checks!(testing_kotlin, testing_rust);
