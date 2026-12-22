package guide.platform

import kotlinx.coroutines.launch
import plyg.kompozr.filekit.FileKitType
import plyg.kompozr.filekit.name
import plyg.kompozr.filekit.readString
import plyg.kompozr.filekit.rememberFilePickerLauncher
import plyg.kompozr.foundation.*
import plyg.kompozr.material3.*
import plyg.kompozr.runtime.*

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
