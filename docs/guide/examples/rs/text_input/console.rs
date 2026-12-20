use kompoz::prelude::*;
use std::cell::RefCell;

// Typed text with the input method (accents, Chinese, Japanese, the phone's keyboard) and no text field: a text
// input session of its own. The input method sends edit commands (text committed, text still being composed,
// a backspace…); an EditProcessor applies them as a text field would.
#[kompozable]
pub fn Console() {
    let line = remember(mutable_state_of(String::new()));
    let input = LocalTextInputService.current();
    let shown = line.clone();
    DisposableEffect((), move || {
        let processor = RefCell::new(EditProcessor::new());
        let shown = shown.clone();
        let session = input.start_input(
            TextEditState::default(),
            ImeOptions::default(),
            move |commands: &[EditCommand]| shown.set(processor.borrow_mut().apply(commands).text().to_string()),
            |_: ImeAction| {},
        );
        on_dispose(move || session.dispose())
    });
    Text(format!("> {}", line.get()));
}
