use kompoz::Icons;
use kompoz::prelude::*;

#[kompozable]
pub fn NotesScreen() {
    let snackbars = remember(SnackbarHostState::new);
    let scope = remember_coroutine_scope();
    let notes = remember(|| mutable_state_of(Vec::<String>::new()));
    Scaffold(
        top_bar = || TopAppBar(title = || Text("Notes")),
        snackbar_host = || SnackbarHost(snackbars.clone()),
        floating_action_button = || {
            FloatingActionButton(
                on_click = || {
                    let mut list = notes.get();
                    list.push(format!("Note {}", list.len() + 1));
                    notes.set(list);
                    let snackbars = snackbars.clone();
                    scope.launch(async move {
                        snackbars.show_snackbar("Note added".to_string()).await;
                    });
                },
                // (Kotlin's Icon(ImageVector) overload: VectorIcon)
                content = || VectorIcon(Icons::Filled::Add(), Some("Add a note".to_string())),
            );
        },
        content = |padding: PaddingValues| {
            // The content gets the space the bars leave as padding.
            Column(
                modifier = Modifier.padding_values(padding).padding(16.dp()),
                content = || {
                    if notes.get().is_empty() {
                        Text("No notes yet");
                    }
                    for note in notes.get() {
                        Text(note);
                    }
                },
            );
        },
    );
}
