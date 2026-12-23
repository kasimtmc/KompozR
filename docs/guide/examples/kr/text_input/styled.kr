package guide.text

import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.text.FontWeight
import dev.kompozr.text.SpanStyle
import dev.kompozr.text.TextOverflow
import dev.kompozr.text.buildAnnotatedString
import dev.kompozr.text.withStyle
import dev.kompozr.ui.Modifier

@Kompozable
fun Headline(author: String, title: String) {
    Column(modifier = Modifier.width(200.dp)) {
        // One text, several styles: the spans of an AnnotatedString.
        Text(
            buildAnnotatedString {
                withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { append(author) }
                append(" wrote")
            },
        )
        // Cut to one line, an ellipsis at the end.
        Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleLarge)
    }
}
