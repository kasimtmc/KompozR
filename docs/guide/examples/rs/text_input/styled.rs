use kompoz::prelude::*;

#[kompozable]
pub fn Headline(author: String, title: String) {
    Column(
        modifier = Modifier.width(200.dp()),
        content = {
            // One text, several styles: the spans of an AnnotatedString.
            Text(build_annotated_string(|b| {
                let bold = SpanStyle { font_weight: Some(FontWeight::Bold), ..SpanStyle::Default };
                b.with_style(bold, |b| b.append(&author));
                b.append(" wrote");
            }));
            // Cut to one line, an ellipsis at the end.
            Text(
                title.clone(),
                max_lines = 1,
                overflow = TextOverflow::Ellipsis,
                style = MaterialTheme::typography().title_large,
            );
        },
    );
}
