package guide.modifiers

import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp

// A modifier of your own is a function of Modifier that chains others.
fun Modifier.outlined(color: Color): Modifier =
    this.border(1.dp, color, RoundedCornerShape(8.dp)).padding(8.dp)

// drawBehind draws under the content, in the element's size.
fun Modifier.unreadDot(unread: Boolean): Modifier =
    this.drawBehind {
        if (unread) drawCircle(Color.Red, radius = 4.dp.toPx(), center = Offset(size.width - 4.dp.toPx(), 4.dp.toPx()))
    }

@Composable
fun Note(text: String, unread: Boolean) {
    Text(text, modifier = Modifier.unreadDot(unread).outlined(Color.Gray))
}
