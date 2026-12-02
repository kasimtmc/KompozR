use kompoz::prelude::*;

// Stateless: shows a value and says when the user wants it changed.
#[kompozable]
pub fn Stepper(value: i32, on_value_change: impl Fn(i32) + Clone + 'static) {
    Row(content = move || {
        let change = on_value_change.clone();
        Button(on_click = move || change(value - 1), content = || Text("-"));
        Text(format!("{value}"));
        let change = on_value_change.clone();
        Button(on_click = move || change(value + 1), content = || Text("+"));
    });
}

// The state lives in the caller, which can share it; remember_saveable keeps it across a restart.
#[kompozable]
pub fn Order() {
    let cups = remember_saveable(|| mutable_state_of(1));
    Column(
        content = move || {
            Stepper(value = cups.get(), on_value_change = move |v: i32| cups.set(v.max(0)));
            Text(if cups.get() == 0 { "No coffee".to_string() } else { format!("{} cups", cups.get()) });
        },
    );
}
