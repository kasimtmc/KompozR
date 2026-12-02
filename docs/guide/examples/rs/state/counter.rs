use kompoz::prelude::*;

#[kompozable]
pub fn Counter() {
    // A small handle to the state, remembered across recompositions; `get` subscribes this scope to it.
    let count = remember(|| mutable_state_of(0));
    Row(content = move || {
        Text(format!("Count: {}", count.get()));
        Button(on_click = move || count.set(count.get() + 1), content = || Text("Add"));
    });
}
