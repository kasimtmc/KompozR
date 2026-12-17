package guide.text

import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.dp
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Modifier

@Kompozable
fun SyncStatus(sent: Int, total: Int, slow: Boolean) {
    // Every text in SmoothText glides to its new height when it wraps to more lines or back; what is below it
    // moves with it instead of jumping.
    SmoothText {
        Column(modifier = Modifier.width(200.dp)) {
            Text("Sent $sent of $total${if (slow) " · the connection is slow, this may take a while" else ""}")
            // This one crossfades its words too: for a text that changes now and then.
            SmoothText(TextTransitionDefaults.crossfade()) {
                Text(if (sent == total) "Done" else "Syncing")
            }
        }
    }
}
