package guide.platform

import kotlinx.coroutines.launch
import plyg.kompozr.foundation.*
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.ClipEntry
import plyg.kompozr.ui.LocalClipboard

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
