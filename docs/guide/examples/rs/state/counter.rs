use kompoz::prelude::*;

#[kompozable]
pub fn Counter() {
    // A state variable, remembered across recompositions: reading it (in `Text`) subscribes this scope to it.
    let mut count = remember(mutable_state_of(0));
    Row(content = {
        Text(format!("Count: {count}"));
        Button(on_click = count += 1, content = { Text("Add") });
    });
}
