package guide.graphics

import dev.kompozr.animation.AnimatedVisibility
import dev.kompozr.animation.animateColorAsState
import dev.kompozr.animation.animateDpAsState
import dev.kompozr.animation.tween
import dev.kompozr.foundation.*
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier
import dev.kompozr.ui.testTag

@Kompozable
fun ExpandingCard() {
    var open by remember { mutableStateOf(false) }
    // A value animated to its target whenever the target changes.
    val color by animateColorAsState(if (open) Color(0xFFD0BCFF) else Color(0xFFE7E0EC), tween(300))
    val padding by animateDpAsState(if (open) 24.dp else 12.dp)
    Column(
        modifier = Modifier.testTag("card").background(color).clickable { open = !open }.padding(padding),
    ) {
        Text("Details")
        // Content that comes in and goes out with a transition (fade and expand by default).
        AnimatedVisibility(visible = open) {
            Text("Shown when open")
        }
    }
}
