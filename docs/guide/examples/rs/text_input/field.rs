use kompoz::prelude::*;
use std::rc::Rc;

#[kompozable]
pub fn NameField() {
    let name = remember_text_field_state();
    Column(
        content = {
            // The field keeps what the user types in `name`; an edit that would make it longer than 20 is refused.
            OutlinedTextField(
                name.clone(),
                label = Some(Rc::new(|_: &dyn TextFieldLabelScope| Text("Name"))),
                input_transformation = Some(InputTransformation.max_length(20)),
                line_limits = TextFieldLineLimits::SingleLine,
            );
            let text = name.text();
            Text(format!("{} / 20", text.chars().count()));
            if !text.trim().is_empty() {
                Text(format!("Hello, {text}"));
            }
        },
    );
}
