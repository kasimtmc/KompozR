package guide.platform

import kotlinx.coroutines.launch
import plyg.kompozr.folder.watch.*
import plyg.kompozr.foundation.*
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.*

// An inbox folder followed as files come and go (the system's own notifications, a burst told at once), its newest
// file shown selected in the file manager, the user's Downloads folder named, and the window taken full screen.
@Kompozable
fun Inbox(folder: String) {
    val scope = rememberCoroutineScope()
    var seen by remember { mutableStateOf(listOf<String>()) }
    var newest by remember { mutableStateOf<String?>(null) }
    var status by remember { mutableStateOf("") }
    val fullscreen: WindowFullscreen = LocalWindowFullscreen.current
    FolderWatchEffect(folder, recursive = true, onError = { e -> status = "Can't watch: $e" }) { events ->
        seen = seen + events.map { event ->
            when (event) {
                is FolderEvent.Created -> {
                    newest = event.path
                    "Added ${event.path}"
                }
                is FolderEvent.Removed -> "Removed ${event.path}"
                is FolderEvent.Modified -> "Changed ${event.path}"
                is FolderEvent.Renamed -> "Renamed ${event.from} to ${event.to}"
                else -> "Too much at once: look again"
            }
        }
    }
    Column {
        Text("Downloads: ${userDirectory(UserDirectory.Downloads) ?: "none"}")
        for (line in seen) Text(line)
        Button(onClick = {
            val file = newest
            if (file != null) {
                scope.launch {
                    val shown = showInFolder(listOf(file))
                    status = if (shown.isSuccess) "Shown" else "Not shown: ${shown.exceptionOrNull()}"
                }
            }
        }) { Text("Show the newest") }
        Button(onClick = { fullscreen.isFullscreen = !fullscreen.isFullscreen }, enabled = fullscreen.isSupported()) {
            Text(if (fullscreen.isFullscreen) "Leave full screen" else "Full screen")
        }
        Text(status)
    }
}
