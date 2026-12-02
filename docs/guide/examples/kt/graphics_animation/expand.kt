package guide.graphics

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp

@Composable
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
