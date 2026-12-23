// A type the prelude doesn't bring into scope, named by its path.

use kompoz::prelude::*;
use kompoz::ui::platform::ClipboardManager;

pub fn copy_greeting(clipboard: &ClipboardManager, name: &str) {
    clipboard.set_text(AnnotatedString::new(format!("Hello, {name}!")));
}

#[kompozable]
pub fn CopyGreeting(name: String) {
    let clipboard: ClipboardManager = LocalClipboardManager.current();
    Button(on_click = { copy_greeting(&clipboard, &name) }, content = { Text("Copy the greeting") });
}
