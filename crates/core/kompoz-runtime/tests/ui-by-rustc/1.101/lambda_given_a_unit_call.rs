// A call given to a lambda parameter is its value (Kotlin's rule): one giving `()` is the braces left out.
use kompoz_runtime::*;

fn save() {}

#[kompozable]
fn Screen() {
    #[kompozable]
    fn Button(on_click: impl Fn() + 'static) {
        on_click();
    }
    Button(on_click = save());
}

fn main() {}
