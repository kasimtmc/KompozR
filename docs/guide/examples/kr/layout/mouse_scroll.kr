package guide.layout

import dev.kompozr.foundation.*
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier

// The whole app: vertical lists scroll by a mouse's drag too (a kiosk's touch-like feel); horizontal ones keep
// the default, the wheel and a drag.
@Kompozable
fun KioskScrolling(content: @Kompozable () -> Unit) {
    val config = DesktopScrollConfig(vertical = DesktopScrollType.WheelAndSwipe)
    CompositionLocalProvider(LocalDesktopScrollConfig provides config) {
        content()
    }
}

// One row of its own: only by a drag, the wheel left to the page around it.
@Kompozable
fun PhotoStrip(photos: List<String>) {
    LazyRow(
        modifier = Modifier.fillMaxWidth().desktopScrollType(DesktopScrollType.Swipe),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        items(photos) { photo ->
            Text(photo, modifier = Modifier.size(120.dp, 80.dp))
        }
    }
}
