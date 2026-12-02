use kompoz_runtime::*;
use std::rc::Rc;

/// A PascalCase #[named] function named as the trait it makes objects of (Compose's `TooltipState(…)`): its builder
/// needs `#[named(dyn)]` to go on the trait's object, else the hidden type of its name clashes with the trait.
trait Ticker {
    fn tick(&self) -> i32;
}

impl Ticker for i32 {
    fn tick(&self) -> i32 {
        *self
    }
}

#[named]
fn Ticker(#[default(0)] start: i32) -> Rc<dyn Ticker> {
    Rc::new(start)
}

fn main() {
    let _ = Ticker().tick();
}
