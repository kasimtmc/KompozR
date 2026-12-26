use kompoz::prelude::*;

// A PDF document's pages one under the other, each rendered at the width it is shown at; why it can't be shown,
// where it can't (no PDF engine on this system, a damaged file).
#[kompozable]
pub fn PdfPages(path: String) {
    let document = remember_pdf_document(path);
    if let Some(error) = document.error() {
        Text(format!("Can't show it: {error}"));
    } else if document.is_loading() {
        Text("Opening…");
    } else {
        Text(format!("{} pages", document.page_count()));
        LazyColumn(
            vertical_arrangement = Arrangement::spaced_by(8.dp()),
            content = |scope: &mut LazyListScope| {
                let document = document.clone();
                scope.items(
                    document.page_count(),
                    item_content = move |index: i32| {
                        PdfPageImage(document.clone(), index, modifier = Modifier.fill_max_width());
                    },
                );
            },
        );
    }
}
