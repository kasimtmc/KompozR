// (stage 19) mpv in the window, as an alternative to KompozR's own media engine: libmpv loaded as the app runs
// (never linked), its picture drawn by mpv's render API into frames KompozR composites (Texture), or in a native layer
// of the window's (NativeLayer: X11's mpv window, Wayland's subsurface). A bundled clip, a video of the user's own or
// a URL; play / pause, stop, ten seconds back and forth, the seek slider and the times, the volume; how the picture
// is shown and what draws it; a property of mpv's own read as a state (`property`), and a command of its own
// (`command`). Where libmpv can't be loaded (not installed; Android and the web, which mpv doesn't come to; the shots,
// KOMPOZ_NO_MPV), the section says so in its place.

@Kompozable
fun MpvSection() {
    Section("MpvPlayer · rememberMpvPlayerState (libmpv)") {
        Text("mpv pencerenin içinde: libmpv çalışırken yüklenir, KompozR'ın kendi medya motoruna bir seçenek.",
             style = MaterialTheme.typography.bodySmall)
        // (the same words wherever it is missing: the shots of every platform are the same picture)
        if (!isMpvAvailable()) {
            Text("mpv bu sistemde yok: libmpv yüklenemedi.", color = MaterialTheme.colorScheme.error,
                 style = MaterialTheme.typography.bodyMedium)
        } else {
            MpvControls()
        }
    }
}

@Kompozable
fun MpvControls() {
    val state = rememberMpvPlayerState()
    var surface by remember { mutableStateOf(MpvSurfaceType.Texture) }
    var url by remember { mutableStateOf("") }
    val clip = remember { Res.getUri("files/video/ornek-1.${clipExtension()}") }
    val openVideo = rememberFilePickerLauncher(type = FileKitType.Video) { file ->
        if (file != null) state.load(file.path)
    }
    MpvPlayer(state = state, modifier = Modifier.fillMaxWidth().aspectRatio(16f / 9f).background(Color.Black),
              surfaceType = surface)
    if (state.isBuffering) LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
    Text(if (state.isIdle) "Bir şey açılmadı" else state.mediaTitle, style = MaterialTheme.typography.titleSmall)
    val duration = state.duration
    Slider(
        value = state.timePos.toFloat(),
        onValueChange = { state.seekTo(it.toDouble()) },
        valueRange = 0f..(if (duration > 0.0) duration.toFloat() else 1f),
        enabled = state.isSeekable,
    )
    Text("${state.timePos.toInt()} / ${duration.toInt()} sn", style = MaterialTheme.typography.bodySmall)
    Row(verticalAlignment = Alignment.CenterVertically) {
        IconButton(onClick = { state.seekBy(-10.0) }) { Icon(Icons.Filled.FastRewind, contentDescription = "10 sn geri") }
        IconButton(onClick = { if (state.isIdle) state.load(clip) else state.togglePause() }) {
            Icon(if (state.isPlaying) Icons.Filled.Pause else Icons.Filled.PlayArrow,
                 contentDescription = if (state.isPlaying) "Duraklat" else "Oynat")
        }
        IconButton(onClick = { state.seekBy(10.0) }) { Icon(Icons.Filled.FastForward, contentDescription = "10 sn ileri") }
        IconButton(onClick = { state.stop() }) { Icon(Icons.Filled.Stop, contentDescription = "Durdur") }
    }
    Text("Ses: ${state.volume.toInt()}%", style = MaterialTheme.typography.bodySmall)
    Slider(value = state.volume.toFloat(), onValueChange = { state.volume = it.toDouble() }, valueRange = 0f..100f)
    FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        FilterChip(selected = surface == MpvSurfaceType.Texture, onClick = { surface = MpvSurfaceType.Texture },
                   label = { Text("Doku (Texture)") })
        FilterChip(selected = surface == MpvSurfaceType.NativeLayer, onClick = { surface = MpvSurfaceType.NativeLayer },
                   label = { Text("Yerel katman (NativeLayer)") })
        FilterChip(selected = state.isMuted, onClick = { state.isMuted = !state.isMuted }, label = { Text("Sessiz") })
    }
    // What draws the picture, and a property of mpv's own followed as a state (the hardware decoder in use).
    Text("Çizen: ${if (state.videoOutput.isEmpty()) "—" else state.videoOutput}", style = MaterialTheme.typography.bodySmall)
    Text("Donanım çözücü (hwdec-current): ${state.property("hwdec-current").asStr() ?: "—"}",
         style = MaterialTheme.typography.bodySmall)
    FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedButton(onClick = { state.load(clip) }) { Text("Örnek klip") }
        OutlinedButton(onClick = { openVideo.launch() }) { Text("Video aç…") }
        // (a command of mpv's own: the next subtitle track, or none after the last)
        OutlinedButton(onClick = { state.command(listOf("cycle", "sub")) }) { Text("Altyazı değiştir") }
    }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedTextField(value = url, onValueChange = { url = it }, modifier = Modifier.weight(1f), singleLine = true,
                          label = { Text("Dosya ya da URL") })
        Button(onClick = { if (url.isNotEmpty()) state.load(url) }, enabled = url.isNotEmpty()) { Text("Aç") }
    }
    val error = state.error
    if (error != null) {
        Text("mpv: ${error.message}", color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
    }
}
