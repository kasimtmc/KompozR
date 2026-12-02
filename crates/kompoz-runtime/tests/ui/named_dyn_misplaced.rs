use kompoz_runtime::*;

/// `#[named(dyn)]` is for a function (named as the trait it makes objects of), and takes nothing else.
struct Counter;

#[named(dyn)]
impl Counter {
    fn add(&self, #[default(1)] by: i32) -> i32 {
        by
    }
}

trait Ticker {}

#[named(dyn Ticker)]
fn Ticker(#[default(0)] start: i32) -> i32 {
    start
}

fn main() {}
