package guide.modifiers

import dev.kompozr.foundation.*
import dev.kompozr.graphics.Color
import dev.kompozr.graphics.Offset
import dev.kompozr.graphics.RoundedCornerShape
import dev.kompozr.graphics.dp
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.Modifier
import dev.kompozr.ui.drawBehind

// A modifier of your own is a function of Modifier that chains others.
fun Modifier.outlined(color: Color): Modifier =
    this.border(1.dp, color, RoundedCornerShape(8.dp)).padding(8.dp)

// drawBehind draws under the content, in the element's size.
fun Modifier.unreadDot(unread: Boolean): Modifier =
    this.drawBehind {
        if (unread) drawCircle(Color.Red, radius = 4.dp.toPx(), center = Offset(size.width - 4.dp.toPx(), 4.dp.toPx()))
    }

@Kompozable
fun Note(text: String, unread: Boolean) {
    Text(text, modifier = Modifier.unreadDot(unread).outlined(Color.Gray))
}
