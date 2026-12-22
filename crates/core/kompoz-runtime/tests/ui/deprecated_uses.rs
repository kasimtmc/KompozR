// (stage 20) A deprecated composable, function or method warns where it is used — a call by name, positional or
// none —, never where it is defined (its hidden function, its builder): `deny` makes the warnings errors here.
#![deny(deprecated)]

use kompoz_runtime::*;

#[deprecated(note = "use NewLabel")]
#[kompozable]
fn OldLabel(#[default(1)] size: i32) {
    let _ = size;
}

#[deprecated(note = "use new_spacing")]
#[kompozable]
fn old_spacing(#[default(1)] size: i32) {
    let _ = size;
}

#[deprecated(note = "use new_width")]
#[named]
fn old_width(#[default(1)] size: i32) -> i32 {
    size
}

struct Ruler;

#[named]
impl Ruler {
    #[deprecated(note = "use measure")]
    fn old_measure(&self, #[default(1)] size: i32) -> i32 {
        size
    }
}

#[kompozable]
fn Screen() {
    OldLabel(size = 2);
    OldLabel();
    old_spacing(size = 3);
    old_spacing();
}

fn plain() -> i32 {
    named_args!(old_width(size = 2)) + old_width() + named_args!(Ruler.old_measure(size = 4)) + Ruler.old_measure()
}

fn main() {
    let _ = (Screen, plain);
}
