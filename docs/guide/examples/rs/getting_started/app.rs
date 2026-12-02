// src/app.rs: the same UI in Rust.

use kompoz::prelude::*;

#[kompozable]
pub fn App() {
    let count = remember(|| mutable_state_of(0));
    MaterialTheme(
        content = move || {
            Surface(
                modifier = Modifier.fill_max_size(),
                content = move || {
                    Column(
                        modifier = Modifier.fill_max_size().padding(24.dp()),
                        vertical_arrangement = Arrangement::spaced_by_aligned(16.dp(), Alignment::CenterVertically),
                        horizontal_alignment = Alignment::CenterHorizontally,
                        content = move || {
                            Text("Hello, KompozR!", style = MaterialTheme::typography().headline_medium);
                            Text(format!("Clicked {} times", count.get()));
                            Button(on_click = move || count.set(count.get() + 1), content = || Text("Click me"));
                        },
                    );
                },
            );
        },
    );
}
