// Braces are a lambda of no parameter, or of one named `it`: one of two names them.
use kompoz_runtime::*;

#[kompozable]
fn Screen() {
    #[kompozable]
    fn Pair(on_pair: impl Fn(i32, i32) + 'static) {
        on_pair(1, 2);
    }
    Pair(on_pair = { println!("a pair") });
}

fn main() {}
