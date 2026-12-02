use kompoz::prelude::*;

// The system's clipboard: its reads and writes are async, so they run in a coroutine.
#[kompozable]
pub fn ShareCode(code: String) {
    let clipboard = LocalClipboard.current();
    let scope = remember_coroutine_scope();
    let pasted = remember(|| mutable_state_of(String::new()));
    Column(
        content = || {
            Button(
                on_click = || {
                    let (clipboard, code) = (clipboard.clone(), code.clone());
                    scope.launch(async move { clipboard.set_clip_entry(Some(ClipEntry::with_plain_text(code))).await });
                },
                content = || Text(format!("Copy {code}")),
            );
            Button(
                on_click = || {
                    let (clipboard, pasted) = (clipboard.clone(), pasted.clone());
                    scope.launch(async move {
                        let entry = clipboard.get_clip_entry().await;
                        pasted.set(entry.and_then(|e| e.read_plain_text()).unwrap_or_default());
                    });
                },
                content = || Text("Paste"),
            );
            Text(format!("Pasted: {}", pasted.get()));
        },
    );
}
