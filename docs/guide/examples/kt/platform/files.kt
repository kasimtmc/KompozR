package guide.platform

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import io.github.vinceglb.filekit.dialogs.FileKitType
import io.github.vinceglb.filekit.dialogs.compose.rememberFilePickerLauncher
import io.github.vinceglb.filekit.name
import io.github.vinceglb.filekit.readString
import kotlinx.coroutines.launch

// The system's file dialog (FileKit): a launcher remembered, launched from a click, its result a PlatformFile.
@Composable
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
