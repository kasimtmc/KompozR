use kompoz::prelude::*;

// The system's file dialog (FileKit): a launcher remembered, launched from a click, its result a PlatformFile.
#[kompozable]
pub fn OpenNote() {
    let scope = remember_coroutine_scope();
    let mut name = remember(mutable_state_of("none".to_string()));
    let mut text = remember(mutable_state_of(String::new()));
    let picker = remember_file_picker_launcher(
        r#type = FileKitType::File(["txt", "md"]),
        on_result = |file: Option<PlatformFile>| {
            if let Some(file) = file {
                scope.launch({
                    name = file.name();
                    text = file.read_string().await;
                });
            }
        },
    );
    Column(
        content = {
            Button(on_click = { picker.launch() }, content = { Text("Open a note") });
            Text(format!("File: {name}"));
            Text(text);
        },
    );
}
