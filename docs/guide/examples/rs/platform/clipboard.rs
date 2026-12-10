use kompoz::prelude::*;

// The system's clipboard: its reads and writes are async, so they run in a coroutine.
#[kompozable]
pub fn ShareCode(code: String) {
    let clipboard = LocalClipboard.current();
    let scope = remember_coroutine_scope();
    let mut pasted = remember(mutable_state_of(String::new()));
    Column(
        content = {
            Button(
                on_click = { scope.launch({ clipboard.set_clip_entry(Some(ClipEntry::with_plain_text(code))).await }) },
                content = { Text(format!("Copy {code}")) },
            );
            Button(
                on_click = {
                    scope.launch({
                        let entry = clipboard.get_clip_entry().await;
                        pasted = entry.and_then(|e| e.read_plain_text()).unwrap_or_default();
                    });
                },
                content = { Text("Paste") },
            );
            Text(format!("Pasted: {pasted}"));
        },
    );
}
