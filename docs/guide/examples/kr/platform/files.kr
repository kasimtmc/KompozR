package guide.platform

import kotlinx.coroutines.launch
import dev.kompozr.filekit.FileKitType
import dev.kompozr.filekit.name
import dev.kompozr.filekit.readString
import dev.kompozr.filekit.rememberFilePickerLauncher
import dev.kompozr.foundation.*
import dev.kompozr.material3.*
import dev.kompozr.runtime.*

// The system's file dialog (FileKit): a launcher remembered, launched from a click, its result a PlatformFile.
@Kompozable
fun OpenNote() {
    val scope = rememberCoroutineScope()
    var name by remember { mutableStateOf("none") }
    var text by remember { mutableStateOf("") }
    val picker = rememberFilePickerLauncher(type = FileKitType.File("txt", "md")) { file ->
        if (file != null) scope.launch {
            name = file.name
            text = file.readString()
        }
    }
    Column {
        Button(onClick = { picker.launch() }) { Text("Open a note") }
        Text("File: $name")
        Text(text)
    }
}
