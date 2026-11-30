// Notes, as FileKit's README writes an app: a text opened from a file, saved to one, a folder's files counted
// (the C++ Kompoz's kompozable test Notes, in Kotlin's syntax).

@Composable
fun Notes() {
    var text by remember { mutableStateOf("") }
    var picked by remember { mutableStateOf("-") }
    val scope = rememberCoroutineScope()
    val open = rememberFilePickerLauncher(type = FileKitType.File("txt", "md")) { file ->
        if (file != null) scope.launch {
            picked = file.name
            text = file.readString()
        }
    }
    val save = rememberFileSaverLauncher(dialogSettings = FileKitDialogSettings(title = "Kaydet")) { file ->
        if (file != null) scope.launch {
            file.writeString(text)
            picked = file.name
        }
    }
    val images = rememberFilePickerLauncher(mode = FileKitMode.Multiple(maxItems = 5), type = FileKitType.Image) { files ->
        picked = files?.joinToString { it.name } ?: "-"
    }
    Column(modifier = Modifier.fillMaxSize().padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(onClick = { open.launch() }) { Text("Aç") }
            Button(onClick = { save.launch(suggestedName = "notlar", defaultExtension = "txt") }) { Text("Kaydet") }
            Button(onClick = { images.launch() }) { Text("Resimler") }
            Button(onClick = {
                scope.launch {
                    val dir = FileKit.openDirectoryPicker()
                    if (dir != null) picked = "${dir.name}: ${dir.list().size}"
                }
            }) { Text("Klasör") }
        }
        Text("Seçilen: $picked")
        OutlinedTextField(value = text, onValueChange = { text = it }, modifier = Modifier.fillMaxWidth().weight(1f))
    }
}
