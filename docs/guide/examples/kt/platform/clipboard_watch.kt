package guide.platform

import plyg.kompozr.foundation.*
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*
import plyg.kompozr.ui.*

// The texts copied while the app runs, newest first: in this app or another, as the platform tells.
@Kompozable
fun CopiedTexts() {
    val clipboard = LocalClipboard.current
    val copied = remember { mutableStateListOf<String>() }
    ClipboardChangedEffect {
        val text = clipboard.getClipEntryNow()?.readPlainText()
        if (text != null) copied.add(0, text)
    }
    Column {
        if (clipboard.watchSupport() == ClipboardWatchSupport.Unsupported) Text("This platform doesn't tell")
        for (text in copied) Text("Copied: $text")
    }
}
