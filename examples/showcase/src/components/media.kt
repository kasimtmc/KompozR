// The video player (Nucleus's media-player over each platform's own engine: GStreamer on Linux, Media3 on Android,
// Media Foundation on Windows, AVFoundation on macOS, a <video> on the web): a playlist of two bundled clips (made
// with GStreamer's test sources; VP8/Vorbis Matroska, and H.264/AAC MP4 copies made with ffmpeg for Windows and
// macOS: `clipExtension`), previous / play / next, repeat and shuffle, the seek slider and the times, the speed, the
// audio and subtitle tracks a clip carries, an external WebVTT file drawn over the picture, fullscreen, a video of
// the user's own.

// The transport: previous, play / pause, next, repeat (off → all → one), shuffle, fullscreen.
@Kompozable
fun PlayerControls(playerState: VideoPlayerState) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        IconButton(onClick = { playerState.previous() }) {
            Icon(Icons.Filled.SkipPrevious, contentDescription = "Önceki")
        }
        IconButton(onClick = { if (playerState.isPlaying) playerState.pause() else playerState.play() }) {
            Icon(if (playerState.isPlaying) Icons.Filled.Pause else Icons.Filled.PlayArrow,
                 contentDescription = if (playerState.isPlaying) "Duraklat" else "Oynat")
        }
        IconButton(onClick = { playerState.next() }) {
            Icon(Icons.Filled.SkipNext, contentDescription = "Sonraki")
        }
        IconButton(onClick = {
            playerState.repeatMode = when (playerState.repeatMode) {
                RepeatMode.OFF -> RepeatMode.ALL
                RepeatMode.ALL -> RepeatMode.ONE
                RepeatMode.ONE -> RepeatMode.OFF
            }
        }) {
            Icon(if (playerState.repeatMode == RepeatMode.ONE) Icons.Filled.RepeatOne else Icons.Filled.Repeat,
                 contentDescription = "Tekrar: ${playerState.repeatMode}",
                 tint = if (playerState.repeatMode == RepeatMode.OFF) LocalContentColor.current.copy(alpha = 0.4f) else MaterialTheme.colorScheme.primary)
        }
        IconButton(onClick = { playerState.shuffle = !playerState.shuffle }) {
            Icon(Icons.Filled.Shuffle, contentDescription = "Karıştır",
                 tint = if (playerState.shuffle) MaterialTheme.colorScheme.primary else LocalContentColor.current.copy(alpha = 0.4f))
        }
        IconButton(onClick = { playerState.toggleFullscreen() }) {
            Icon(if (playerState.isFullscreen) Icons.Filled.FullscreenExit else Icons.Filled.Fullscreen, contentDescription = "Tam ekran")
        }
    }
}

@Kompozable
fun VideoPlayerSection() {
    val playerState = rememberVideoPlayerState()
    val playlist = remember {
        listOf(
            MediaItem(Res.getUri("files/video/ornek-1.$clipExtension"), title = "Renk çubukları"),
            MediaItem(Res.getUri("files/video/ornek-2.$clipExtension"), title = "Top"),
        )
    }
    val webVtt = remember { SubtitleTrack(label = "English (WebVTT)", language = "en", src = Res.getUri("files/video/ornek-2.en.vtt")) }
    LaunchedEffect(playerState) {
        playerState.availableSubtitleTracks.add(webVtt)
        playerState.setPlaylist(playlist, initializeplayerState = InitialPlayerState.PAUSE)
    }
    val openVideo = rememberFilePickerLauncher(type = FileKitType.Video) { file ->
        if (file != null) playerState.openFile(file)
    }
    Section("Video oynatıcı (Nucleus media-player)") {
        VideoPlayerSurface(
            playerState = playerState,
            modifier = Modifier.fillMaxWidth().aspectRatio(16f / 9f).background(Color.Black),
            overlay = {
                // (fullscreen, the controls go with the picture)
                if (playerState.isFullscreen) {
                    Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.BottomCenter) {
                        Surface(color = Color.Black.copy(alpha = 0.6f), contentColor = Color.White) { PlayerControls(playerState) }
                    }
                }
            },
        )
        if (playerState.isLoading) LinearProgressIndicator(modifier = Modifier.fillMaxWidth())
        val item = playerState.playlist.getOrNull(playerState.currentIndex)
        Text("${playerState.currentIndex + 1} / ${playerState.playlist.size} · ${item?.title ?: playerState.metadata.title ?: ""}",
             style = MaterialTheme.typography.titleSmall)
        Slider(
            value = playerState.sliderPos,
            onValueChange = { playerState.seekStart(it) },
            onValueChangeFinished = { playerState.seekFinished() },
            valueRange = 0f..1000f,
        )
        Text("${playerState.positionText} / ${playerState.durationText}", style = MaterialTheme.typography.bodySmall)
        PlayerControls(playerState)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            listOf(0.5f, 1f, 1.5f, 2f).forEach { speed ->
                FilterChip(selected = playerState.playbackSpeed == speed, onClick = { playerState.playbackSpeed = speed },
                           label = { Text("${speed}x") })
            }
        }
        val audioTracks = playerState.tracks.filter { it.type == TrackType.AUDIO }
        if (audioTracks.size > 1) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Ses:", modifier = Modifier.align(Alignment.CenterVertically))
                audioTracks.forEach { track ->
                    FilterChip(selected = track.selected, onClick = { playerState.selectTrack(track) },
                               label = { Text(track.label ?: track.language ?: track.id) })
                }
            }
        }
        val textTracks = playerState.tracks.filter { it.type == TrackType.TEXT }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Altyazı:", modifier = Modifier.align(Alignment.CenterVertically))
            FilterChip(selected = playerState.cues.isEmpty() && !playerState.subtitlesEnabled,
                       onClick = { playerState.clearTrackSelection(TrackType.TEXT); playerState.disableSubtitles() },
                       label = { Text("Kapalı") })
            textTracks.forEach { track ->
                FilterChip(selected = track.selected, onClick = { playerState.disableSubtitles(); playerState.selectTrack(track) },
                           label = { Text(track.label ?: track.language ?: track.id) })
            }
            playerState.availableSubtitleTracks.forEach { track ->
                val name = track.label
                val chosen = playerState.currentSubtitleTrack?.src == track.src
                FilterChip(selected = chosen,
                           onClick = { playerState.clearTrackSelection(TrackType.TEXT); playerState.selectSubtitleTrack(track) },
                           label = { Text(name) })
            }
        }
        OutlinedButton(onClick = { openVideo.launch() }) { Text("Video aç…") }
        val error = playerState.error
        if (error != null) {
            Text(
                when (error) {
                    is VideoPlayerError.CodecError -> "Kodek desteklenmiyor: ${error.message}"
                    is VideoPlayerError.NetworkError -> "Ağ hatası: ${error.message}"
                    is VideoPlayerError.SourceError -> "Kaynak okunamadı: ${error.message}"
                    is VideoPlayerError.UnknownError -> "Oynatılamadı: ${error.message}"
                },
                color = MaterialTheme.colorScheme.error,
                style = MaterialTheme.typography.bodySmall,
            )
        }
    }
}
