package guide.modifiers

import plyg.kompozr.foundation.*
import plyg.kompozr.graphics.Color
import plyg.kompozr.graphics.RoundedCornerShape
import plyg.kompozr.graphics.dp
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.Modifier
import plyg.kompozr.ui.clip
import plyg.kompozr.ui.testTag

// Modifiers apply in order, from the outside in.
@Kompozable
fun Tag(label: String, onClick: () -> Unit) {
    Text(
        label,
        modifier = Modifier
            .testTag("tag")
            .padding(4.dp)                       // space outside: not clickable, not colored
            .clip(RoundedCornerShape(16.dp))     // the ripple and the background keep to the shape
            .background(Color(0xFFE8DEF8))
            .clickable(onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 6.dp), // space inside: clickable and colored
    )
}
