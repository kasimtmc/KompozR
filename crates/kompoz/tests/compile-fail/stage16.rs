// Kotlin the syntax doesn't translate yet: an error saying it comes with stage 16, on the Kotlin construct.

use kompoz::prelude::*;

kompoz! {
    enum class Level(var weight: Int) {
        Low(1),
        High(2),
    }
}

fn main() {}
