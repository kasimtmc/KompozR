use kompoz::prelude::*;

// Stateless: shows a value and says when the user wants it changed.
#[kompozable]
pub fn Stepper(value: i32, on_value_change: impl Fn(i32) + Clone + 'static) {
    Row(content = {
        Button(on_click = { on_value_change(value - 1) }, content = { Text("-") });
        Text(format!("{value}"));
        Button(on_click = { on_value_change(value + 1) }, content = { Text("+") });
    });
}

// The state lives in the caller, which can share it; remember_saveable keeps it across a restart.
#[kompozable]
pub fn Order() {
    let mut cups = remember_saveable(mutable_state_of(1));
    Column(
        content = {
            Stepper(value = cups, on_value_change = { cups = it.max(0) });
            Text(if cups == 0 { "No coffee".to_string() } else { format!("{cups} cups") });
        },
    );
}
