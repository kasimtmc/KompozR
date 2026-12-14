package guide.layout

import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.dp
import plyg.kompozr.graphics.sp
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.scaling.*
import plyg.kompozr.ui.Modifier

// A page that scales with its window: padding and title between a floor and a ceiling, actions hidden by
// priority as the window narrows, lines no wider than reads well.
@Kompozable
fun ArticlePage(body: String, onShare: () -> Unit) {
    SmoothScaling {
        Column(
            modifier = Modifier.padding(fluid(8.dp, 24.dp)),
            verticalArrangement = Arrangement.spacedBy(fluid(8.dp, 16.dp)),
        ) {
            Text("Smooth scaling", fontSize = fluid(20.sp, 32.sp))
            AdaptiveRow(overflow = Overflow.HideByPriority) {
                Button(onClick = onShare, modifier = Modifier.overflowPriority(2)) { Text("Share") }
                OutlinedButton(onClick = {}, modifier = Modifier.overflowPriority(1)) { Text("Print") }
                TextButton(onClick = {}) { Text("Export") }
            }
            Text(body, modifier = Modifier.readableWidth(maxCharacters = 60))
        }
    }
}
