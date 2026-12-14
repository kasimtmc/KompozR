use kompoz::prelude::*;

// The texts copied while the app runs, newest first: in this app or another, as the platform tells.
#[kompozable]
pub fn CopiedTexts() {
    let clipboard = LocalClipboard.current();
    let copied = remember(mutable_state_list_of(Vec::<String>::new()));
    let (c, list) = (clipboard.clone(), copied.clone());
    ClipboardChangedEffect(
        on_change = move || {
            if let Some(text) = c.get_clip_entry_now().and_then(|e| e.read_plain_text()) {
                list.add_at(0, text);
            }
        },
    );
    Column(
        content = {
            if clipboard.watch_support() == ClipboardWatchSupport::Unsupported {
                Text("This platform doesn't tell");
            }
            for text in copied.to_vec() {
                Text(format!("Copied: {text}"));
            }
        },
    );
}
