use kompoz::prelude::*;
use std::rc::Rc;

#[kompozable]
pub fn NameField() {
    let name = remember(|| mutable_state_of(String::new()));
    Column(
        content = move || {
            // The field shows `name`; what the user types comes back through on_value_change. (Kotlin's
            // OutlinedTextField(value, onValueChange) is StringOutlinedTextField: OutlinedTextField takes a
            // TextFieldState.)
            let set = name.clone();
            StringOutlinedTextField(
                name.get(),
                move |typed: String| set.set(typed.chars().take(20).collect()),
                label = Some(Rc::new(kompozable_lambda!(|| Text("Name")))),
                single_line = true,
            );
            Text(format!("{} / 20", name.get().chars().count()));
            if !name.get().trim().is_empty() {
                Text(format!("Hello, {}", name.get()));
            }
        },
    );
}
