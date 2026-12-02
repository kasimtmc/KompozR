package guide.tools

import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.tooling.preview.Preview

@Composable
fun Badge(count: Int) {
    Text(if (count > 99) "99+" else "$count")
}

// Previews: drawn by the editor's preview pane on save, or opened with `cargo xtask preview`.
@Preview(name = "Few", showBackground = true)
@Composable
fun BadgePreview() {
    MaterialTheme { Badge(count = 3) }
}

@Preview(name = "Many", widthDp = 120, locale = "tr")
@Composable
fun ManyBadgePreview() {
    MaterialTheme { Badge(count = 120) }
}
