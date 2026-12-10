// src/app.rs: the same UI in Rust.

use kompoz::prelude::*;

#[kompozable]
pub fn App() {
    let mut count = remember(mutable_state_of(0));
    MaterialTheme(
        content = {
            Surface(
                modifier = Modifier.fill_max_size(),
                content = {
                    Column(
                        modifier = Modifier.fill_max_size().padding(24.dp()),
                        vertical_arrangement = Arrangement::spaced_by_aligned(16.dp(), Alignment::CenterVertically),
                        horizontal_alignment = Alignment::CenterHorizontally,
                        content = {
                            Text("Hello, KompozR!", style = MaterialTheme::typography().headline_medium);
                            Text(format!("Clicked {count} times"));
                            Button(on_click = count += 1, content = { Text("Click me") });
                        },
                    );
                },
            );
        },
    );
}
