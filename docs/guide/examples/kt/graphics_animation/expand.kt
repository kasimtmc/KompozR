package guide.graphics

import plyg.kompozr.animation.AnimatedVisibility
import plyg.kompozr.animation.animateColorAsState
import plyg.kompozr.animation.animateDpAsState
import plyg.kompozr.animation.tween
import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.Color
import plyg.kompozr.graphics.dp
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Modifier
import plyg.kompozr.ui.testTag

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
