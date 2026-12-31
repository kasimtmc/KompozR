use kompoz::prelude::*;

// A file copied into a folder as a stream, its progress shown as it goes, then renamed there.
#[kompozable]
pub fn CopyWithProgress(file: PlatformFile, folder: PlatformFile) {
    let scope = remember_coroutine_scope();
    let mut progress = remember(mutable_state_of(0f32));
    let mut status = remember(mutable_state_of(String::new()));
    Column(
        content = {
            Button(
                on_click = {
                    let (file, folder) = (file.clone(), folder.clone());
                    scope.launch({
                        let copy = file
                            .copy_to_with_progress(&folder, |copied, total| {
                                if total > 0 {
                                    progress = copied as f32 / total as f32;
                                }
                            })
                            .await;
                        let renamed = copy.rename(format!("copy of {}", file.name())).await;
                        status = format!("Copied as {}", renamed.name());
                    });
                },
                content = { Text("Copy") },
            );
            LinearProgressIndicator(progress = move || progress);
            Text(status);
        },
    );
}
