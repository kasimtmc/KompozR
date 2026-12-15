// (stage 19) The desktop's services from content: a folder watched (FolderWatchEffect: what is made, changed,
// renamed and removed in it), the user's folders (userDirectory: XDG's user-dirs.dirs, Windows' Known Folders,
// macOS's and Android's), a file shown selected in the file manager (showInFolder) and a link opened with its answer
// (openUriForResult), and the window full screen from the content (LocalWindowFullscreen, FullscreenEffect).

@Kompozable
fun DesktopServicesSection() {
    val cs = MaterialTheme.colorScheme
    val typography = MaterialTheme.typography
    val scope = rememberCoroutineScope()
    val folder = remember { watchedFolder() }
    var made by remember { mutableStateOf(0) }
    var events by remember { mutableStateOf(listOf<String>()) }
    var folders by remember { mutableStateOf(listOf<String>()) }
    var status by remember { mutableStateOf("") }
    var whileShown by remember { mutableStateOf(false) }
    val fullscreen: WindowFullscreen = LocalWindowFullscreen.current
    val caption: @Kompozable (String) -> Unit = { text -> Text(text, color = cs.onSurfaceVariant, style = typography.bodyMedium) }
    FolderWatchEffect(folder, onError = { e -> status = "İzlenemiyor: $e" }) { batch ->
        events = (describeFolderEvents(batch) + events).take(6)
    }
    Section("FolderWatchEffect · userDirectory · showInFolder · tam ekran") {
        caption("Geçici klasördeki \"kompozr-vitrin\" izleniyor: düğmeler bir dosya yapar, adını değiştirir, siler; " +
                    "sistemin bildirdikleri (inotify, ReadDirectoryChangesW, FSEvents) aşağıda.")
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(onClick = { made += 1; makeWatchedFile(made) }) { Text("Dosya yap") }
            OutlinedButton(onClick = { renameWatchedFile(made) }, enabled = made > 0) { Text("Adını değiştir") }
            OutlinedButton(onClick = { removeWatchedFiles() }, enabled = made > 0) { Text("Sil") }
        }
        Column(modifier = Modifier.fillMaxWidth().background(cs.surfaceContainerHighest, RoundedCornerShape(12.dp)).padding(12.dp),
               verticalArrangement = Arrangement.spacedBy(4.dp)) {
            if (events.isEmpty()) Text("Henüz bir şey olmadı", color = cs.onSurfaceVariant, style = typography.bodySmall)
            for (e in events) Text(e, style = typography.bodySmall)
        }
        caption("Kullanıcının klasörleri: Linux'ta user-dirs.dirs (dile göre adlarıyla), Windows'ta Known Folders, macOS'ta ve " +
                    "Android'de sistemin kendi klasörleri.")
        OutlinedButton(onClick = { folders = userFolderLines() }) { Text("Klasörlerimi göster") }
        for (line in folders) Text(line, style = typography.bodySmall)
        caption("Dosya yöneticisinde seçili göster (Linux'ta FileManager1, Windows'ta Explorer, macOS'ta Finder) ve " +
                    "bir bağlantıyı açıp sonucunu al.")
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = {
                scope.launch {
                    val shown = showInFolder(listOf(watchedFilePath(made)))
                    status = if (shown.isSuccess) "Klasöründe gösterildi" else "Gösterilemedi: ${shown.exceptionOrNull()}"
                }
            }, enabled = made > 0) { Text("Klasöründe göster") }
            OutlinedButton(onClick = {
                scope.launch {
                    val opened = openUriForResult("https://github.com/kasimtmc/KompozR")
                    status = if (opened.isSuccess) "Bağlantı açıldı" else "Açılamadı: ${opened.exceptionOrNull()}"
                }
            }) { Text("Bağlantıyı aç") }
        }
        if (status.isNotEmpty()) Text(status, color = cs.primary, style = typography.bodyMedium)
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            Switch(checked = fullscreen.isFullscreen, onCheckedChange = { fullscreen.isFullscreen = it }, enabled = fullscreen.isSupported())
            Text("Pencere tam ekran (LocalWindowFullscreen)", modifier = Modifier.weight(1f), style = typography.bodyMedium)
        }
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            Checkbox(checked = whileShown, onCheckedChange = { whileShown = it })
            Text("Bu bölüm görünürken tam ekran (FullscreenEffect)", modifier = Modifier.weight(1f), style = typography.bodyMedium)
        }
        if (whileShown) FullscreenEffect()
    }
}
