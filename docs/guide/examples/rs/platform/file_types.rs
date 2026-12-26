use kompoz::prelude::*;

// A file manager's row: the file type's icon (by its name), its name and its MIME type.
#[kompozable]
pub fn FileRow(name: String) {
    let file_type = FileType::of_file_name(&name);
    let mime_type = kompoz::mime::guess_content_type_from_name(&name).unwrap_or("unknown");
    Row(
        vertical_alignment = Alignment::CenterVertically,
        content = || {
            VectorIcon(file_type.outlined_icon(), None);
            Spacer(Modifier.width(8.dp()));
            Column(
                content = || {
                    Text(name.clone());
                    Text(mime_type, style = MaterialTheme::typography().body_small);
                },
            );
        },
    );
}
