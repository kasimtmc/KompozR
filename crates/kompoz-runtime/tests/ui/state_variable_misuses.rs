// A state variable is its value: the handle's methods, changing a copy in place, `&mut` of it are errors that say
// what to write.
use kompoz_runtime::*;

#[derive(Clone, PartialEq)]
struct Point {
    x: i32,
}

#[kompozable]
fn Screen() {
    let mut count = remember(mutable_state_of(0));
    let mut items = remember(mutable_state_of(vec![1]));
    let mut point = remember(mutable_state_of(Point { x: 0 }));
    count.set(1);
    items.push(2);
    let r = &mut items;
    point.x = 3;
    point.x += 1;
    let _ = r;
}

fn main() {}
