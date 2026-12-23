package guide.platform

import kotlinx.coroutines.launch
import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*
import dev.kompozr.ui.ClipEntry
import dev.kompozr.ui.LocalClipboard

// The system's clipboard: its reads and writes suspend, so they run in a coroutine.
@Kompozable
fun ShareCode(code: String) {
    val clipboard = LocalClipboard.current
    val scope = rememberCoroutineScope()
    var pasted by remember { mutableStateOf("") }
    Column {
        Button(onClick = { scope.launch { clipboard.setClipEntry(ClipEntry.withPlainText(code)) } }) { Text("Copy $code") }
        Button(onClick = { scope.launch { pasted = clipboard.getClipEntry()?.readPlainText() ?: "" } }) { Text("Paste") }
        Text("Pasted: $pasted")
    }
}
