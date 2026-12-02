package guide.platform

import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.painter.ColorPainter
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.*

// An app of a window and a tray icon; the window can be closed and opened again from the tray.
@Composable
fun ApplicationScope.Messenger() {
    var open by remember { mutableStateOf(true) }
    val tray = rememberTrayState()
    Tray(icon = ColorPainter(Color(0xFF6750A4)), state = tray, tooltip = "Messenger", onAction = { open = true }) {
        Item("Open", onClick = { open = true })
        Item("Quit", onClick = ::exitApplication)
    }
    if (open) {
        Window(
            onCloseRequest = { open = false },
            title = "Messenger",
            state = rememberWindowState(size = DpSize(400.dp, 300.dp)),
        ) {
            // A notification, through the tray icon's state.
            Button(onClick = { tray.sendNotification(Notification("Messenger", "A new message", Notification.Type.Info)) }) {
                Text("Notify")
            }
        }
    }
}

fun main() = application { Messenger() }
