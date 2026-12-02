package guide.tools

import plyg.kompozr.material3.*
import plyg.kompozr.preview.Preview
import plyg.kompozr.preview.PreviewParameter
import plyg.kompozr.preview.PreviewParameterProvider
import plyg.kompozr.runtime.*

@Kompozable
fun Badge(count: Int) {
    Text(if (count > 99) "99+" else "$count")
}

// Previews: drawn by the editor's preview pane on save, or opened with `cargo xtask preview`.
@Preview(name = "Few", showBackground = true)
@Kompozable
fun BadgePreview() {
    MaterialTheme { Badge(count = 3) }
}

@Preview(name = "Many", widthDp = 120, locale = "tr")
@Kompozable
fun ManyBadgePreview() {
    MaterialTheme { Badge(count = 120) }
}

// One preview for each value a provider gives: "CountsPreview (count 0)", "CountsPreview (count 1)", …
class CountProvider : PreviewParameterProvider<Int> {
    override val values = listOf(0, 7, 120)
}

@Preview
@Kompozable
fun CountsPreview(@PreviewParameter(CountProvider::class) count: Int) {
    MaterialTheme { Badge(count = count) }
}
