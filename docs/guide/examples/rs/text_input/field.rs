use kompoz::prelude::*;
use std::rc::Rc;

#[kompozable]
pub fn NameField() {
    let mut name = remember(mutable_state_of(String::new()));
    Column(
        content = {
            // The field shows `name`; what the user types comes back through on_value_change, as `it`. (Kotlin's
            // OutlinedTextField(value, onValueChange) is StringOutlinedTextField: OutlinedTextField takes a
            // TextFieldState.)
            StringOutlinedTextField(
                name,
                { name = it.chars().take(20).collect() },
                label = Some(Rc::new(kompozable_lambda!(|| Text("Name")))),
                single_line = true,
            );
            Text(format!("{} / 20", name.chars().count()));
            if !name.trim().is_empty() {
                Text(format!("Hello, {name}"));
            }
        },
    );
}
