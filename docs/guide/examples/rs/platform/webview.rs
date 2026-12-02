use kompoz::prelude::*;

// A web page in the UI, by the platform's own engine; its state says what it shows.
#[kompozable]
pub fn Browser() {
    let state = remember_web_view_state("https://example.org");
    let navigator = remember_web_view_navigator();
    Column(
        content = || {
            Row(content = || {
                Button(
                    on_click = || navigator.navigate_back(),
                    enabled = navigator.can_go_back(),
                    content = || Text("Back"),
                );
                Text(state.page_title().unwrap_or_else(|| "Loading…".to_string()));
            });
            WebView(state.clone(), navigator = navigator.clone(), modifier = Modifier.fill_max_size());
        },
    );
}
