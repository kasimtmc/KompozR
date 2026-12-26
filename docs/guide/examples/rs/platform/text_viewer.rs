use kompoz::prelude::*;

// A log file viewed however big it is: its rows read in pieces as they are shown, line numbers, a search field and
// a button to the next match.
#[kompozable]
pub fn LogViewer(path: String) {
    let state = remember_text_viewer_state(path);
    let scope = remember_coroutine_scope();
    let query = remember_text_field_state();
    // A search for what is typed, run again as it changes.
    let typed = query.text().to_string();
    LaunchedEffect(typed.clone(), {
        let state = state.clone();
        async move { state.search(&typed, true) }
    });
    Column(
        modifier = Modifier.fill_max_size(),
        content = || {
            Row(
                vertical_alignment = Alignment::CenterVertically,
                content = || {
                    OutlinedTextField(query.clone(), modifier = Modifier.weight(1.0));
                    Text(format!("{} found", state.match_count()));
                    let (scope, s) = (scope.clone(), state.clone());
                    TextButton(
                        on_click = move || {
                            let s = s.clone();
                            scope.launch(async move { s.next_match().await });
                        },
                        content = || Text("Next"),
                    );
                },
            );
            if let Some(error) = state.error() {
                Text(format!("Can't open it: {error}"));
            }
            TextViewer(state.clone(), modifier = Modifier.weight(1.0));
        },
    );
}
