package guide.modifiers

import dev.kompozr.foundation.*
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.RoundedCornerShape
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier
import dev.kompozr.ui.clip
import dev.kompozr.ui.testTag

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
