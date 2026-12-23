// A file that brings in what it uses by name, without the prelude.

use kompoz::foundation::layout::SizeModifiers; // a modifier's trait (`.height(…)`)
use kompoz::foundation::lazy::{LazyColumn, LazyListScope}; // items of a core crate's module
use kompoz::graphics::UnitExt; // `80.dp()`
use kompoz::kompozable;
use kompoz::material3::carousel::HorizontalMultiBrowseCarousel; // one item of a library's submodule
use kompoz::material3::carousel::{CarouselItemScope, remember_carousel_state};
use kompoz::material3::pulltorefresh::*; // a library's submodule, whole
use kompoz::material3::*; // a library, whole: Text, MaterialTheme, Button, …
use kompoz::ui::Modifier;

const BOOKS: [&str; 3] = ["Dune", "Emma", "Ulysses"];

#[kompozable]
pub fn Shelf() {
    PullToRefreshBox(
        is_refreshing = false,
        on_refresh = || {},
        content = || {
            LazyColumn(
                content = |this: &mut LazyListScope| {
                    this.item(content = || Text("Shelf"));
                    this.item(
                        content = || {
                            HorizontalMultiBrowseCarousel(
                                state = remember_carousel_state(item_count = || BOOKS.len() as i32),
                                preferred_item_width = 120.dp(),
                                modifier = Modifier.height(80.dp()),
                                content = |_: &CarouselItemScope, index: i32| Text(BOOKS[index as usize]),
                            );
                        },
                    );
                },
            );
        },
    );
}
