// The video player (Nucleus's media-player over each platform's own engine: GStreamer on Linux, Media3 on Android,
// Media Foundation on Windows, AVFoundation on macOS, a <video> on the web): a playlist of two bundled clips (made
// with GStreamer's test sources; VP8/Vorbis Matroska, and H.264/AAC MP4 copies made with ffmpeg for Windows and
// macOS: `clipExtension()`), previous / play / next, repeat and shuffle, the seek slider and the times, the speed, the
// audio and subtitle tracks a clip carries, an external WebVTT file drawn over the picture, fullscreen, a video of
// the user's own; the audio effects (the loudness, a five-band equalizer, silences skipped, the output level).
// The player shows in the system's media controls (Nucleus's media-session: MPRIS on Linux, the media
// flyout on Windows, Now Playing on macOS, the media notification on Android, the browser's media hub), whose
// buttons drive it. Adaptive streams (an HLS and a DASH test stream of the network's), their variants as video tracks,
// and the item playing downloaded for offline playback (Nucleus's media-hls, -dash and MediaDownloads), where the
// platform has an engine. Then Nucleus's AudioPlayer: a bundled tune (`audioExtension()`), looped, its volume and rate,
// shown in the media controls too, with a library of the bundled media the system's media browsers play from.
// (stage 18) The video drawn through Media3's effects while it plays (setVideoEffects: the media transformer's, which
// exports them on Android): none, black and white, or turned with a caption (`videoEffectsOf`).

// (Android's drawable icon, for picture-in-picture's actions: Material's `Icon` stays the composable)
import android.graphics.drawable.Icon as DrawableIcon

// The equalizer's bands, in Hz.
val equalizerBands = listOf(60f, 250f, 1000f, 4000f, 12000f)

// The audio effects: the MediaPlaybackState settings the player's own API doesn't mirror (Nucleus's
// `playbackState`): the loudness gain, the equalizer's bands, skipping silences, and the output level as a meter
// (read as the position ticks: the level is the engine's, not a state).
@Kompozable
fun AudioEffectsControls(playerState: VideoPlayerState) {
    val playback = playerState.playback
    Text("Ses efektleri", style = MaterialTheme.typography.titleSmall)
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text("Yükseltme ${playback.loudnessGainDb.toInt()} dB", modifier = Modifier.width(150.dp))
        Slider(value = playback.loudnessGainDb, onValueChange = { playback.loudnessGainDb = it },
               modifier = Modifier.weight(1f), valueRange = 0f..20f)
    }
    val bands = playback.equalizer
    equalizerBands.forEach { hz ->
        val gain = bands.find { it.frequencyHz == hz }?.gainDb ?: 0f
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(if (hz >= 1000f) "${(hz / 1000f).toInt()} kHz ${gain.toInt()} dB" else "${hz.toInt()} Hz ${gain.toInt()} dB",
                 modifier = Modifier.width(150.dp))
            Slider(value = gain,
                   onValueChange = { value ->
                       playback.equalizer = equalizerBands.map { f ->
                           EqualizerBand(f, if (f == hz) value else (playback.equalizer.find { it.frequencyHz == f }?.gainDb ?: 0f))
                       }
                   },
                   modifier = Modifier.weight(1f), valueRange = -15f..15f)
        }
    }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        FilterChip(selected = playback.skipSilence, onClick = { playback.skipSilence = !playback.skipSilence },
                   label = { Text("Sessizliği atla") })
        OutlinedButton(onClick = { playback.loudnessGainDb = 0f; playback.equalizer = listOf() }) { Text("Sıfırla") }
    }
    // (the position read: the meter follows its ticks)
    val ticks = playerState.positionText
    val level = playback.outputLevelDb
    val db = level ?: -100f
    Text(if (level == null) "Çıkış düzeyi: —" else "Çıkış düzeyi: ${db.toInt()} dBFS", style = MaterialTheme.typography.bodySmall)
    LinearProgressIndicator(progress = { if (ticks.isEmpty()) 0f else (db + 60f) / 60f }, modifier = Modifier.fillMaxWidth())
}

// The video effects a chip chooses: none, black and white, or turned a little with a caption over the picture.
fun videoEffectsOf(choice: Int): List<Effect> = when (choice) {
    1 -> listOf(HslAdjustment.Builder().adjustSaturation(-100f).build())
    2 -> listOf(
        ScaleAndRotateTransformation.Builder().setRotationDegrees(10f).build(),
        OverlayEffect(listOf(TextOverlay.createStaticTextOverlay(
            "KompozR", StaticOverlaySettings.Builder().setBackgroundFrameAnchor(0f, -0.7f).build()))),
    )
    else -> listOf()
}

@Kompozable
fun VideoEffectsControls(playerState: VideoPlayerState) {
    var chosen by remember { mutableStateOf(0) }
    FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("Efekt:", modifier = Modifier.align(Alignment.CenterVertically))
        listOf("Yok", "Siyah-beyaz", "Döndür + yazı").forEachIndexed { i, name ->
            FilterChip(selected = chosen == i, onClick = { chosen = i; playerState.setVideoEffects(videoEffectsOf(i)) },
                       label = { Text(name) })
        }
    }
}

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

// Two public test streams (Big Buck Bunny, from the network): HLS and MPEG-DASH.
val streamItems = listOf(
    MediaItem("https://test-streams.mux.dev/x36xhzz/x36xhzz.m3u8", title = "HLS: Big Buck Bunny"),
    MediaItem("https://dash.akamaized.net/akamai/bbb_30fps/bbb_30fps.mpd", title = "DASH: Big Buck Bunny"),
)

// The streams opened, their variants chosen (a chosen one caps the adaptation; "Otomatik": the engine's choice), and
// the item playing downloaded (MediaDownloads: its progress, paused, resumed, removed; once stored it plays offline).
@Kompozable
fun StreamControls(playerState: VideoPlayerState) {
    FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("Akış:", modifier = Modifier.align(Alignment.CenterVertically))
        streamItems.forEach { stream ->
            val title = stream.title ?: stream.uri
            AssistChip(onClick = { playerState.setPlaylist(listOf(stream), initializeplayerState = InitialPlayerState.PLAY) },
                       label = { Text(title) })
        }
    }
    val variants = playerState.tracks.filter { it.type == TrackType.VIDEO }
    if (variants.size > 1) {
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Görüntü:", modifier = Modifier.align(Alignment.CenterVertically))
            AssistChip(onClick = { playerState.clearTrackSelection(TrackType.VIDEO) }, label = { Text("Otomatik") })
            variants.forEach { track ->
                val height = track.height
                FilterChip(selected = track.selected, onClick = { playerState.selectTrack(track) },
                           label = { Text("${height}p") })
            }
        }
    }
    val downloads = MediaDownloads.downloads.collectAsState()
    val uri = playerState.playlist.getOrNull(playerState.currentIndex)?.uri ?: ""
    if (uri.startsWith("http")) {
        val download = downloads.value.find { it.uri == uri }
        val state = download?.state
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (state == null || state == DownloadState.FAILED) {
                OutlinedButton(onClick = { MediaDownloads.download(uri) }) { Text("İndir") }
            } else if (state == DownloadState.PAUSED) {
                OutlinedButton(onClick = { MediaDownloads.resume(uri) }) { Text("Sürdür") }
            } else if (state != DownloadState.COMPLETED) {
                OutlinedButton(onClick = { MediaDownloads.pause(uri) }) { Text("Duraklat") }
            }
            if (download != null) {
                OutlinedButton(onClick = { MediaDownloads.remove(uri) }) { Text("Sil") }
                val kb = download.bytesDownloaded / 1024
                Text(if (state == DownloadState.COMPLETED) "Cihazda (${kb} KB)" else "${download.state}: ${kb} KB",
                     style = MaterialTheme.typography.bodySmall)
            }
        }
    }
}

// The video player, kept by the components screen's ViewModel (its back stack entry's) rather than remembered by the
// section: in picture-in-picture the app shows the video alone (ShowcaseApp), the section leaving the composition, and
// back from it the section shows the same player, playing on where it was. Released as the entry goes.
class VideoViewModel : ViewModel() {
    val playerState = createVideoPlayerState()

    init {
        playerState.availableSubtitleTracks.add(
            SubtitleTrack(label = "English (WebVTT)", language = "en", src = Res.getUri("files/video/ornek-2.en.vtt")))
        playerState.setPlaylist(
            listOf(
                MediaItem(Res.getUri("files/video/ornek-1.${clipExtension()}"), title = "Renk çubukları"),
                MediaItem(Res.getUri("files/video/ornek-2.${clipExtension()}"), title = "Top"),
            ),
            initializeplayerState = InitialPlayerState.PAUSE)
    }

    override fun onCleared() {
        playerState.dispose()
    }
}

// The video picture-in-picture shows (ShowcaseApp, alone in the small window): the video player section's, set while
// the section is composed.
class PipVideoHolder {
    var playerState: VideoPlayerState? by mutableStateOf(null)
}

val LocalPipVideo = staticCompositionLocalOf { PipVideoHolder() }

// Picture-in-picture's parameters: the clips' 16:9, entered by itself as the user leaves the app when `autoEnter`
// (where its window grows from: the surface's, Modifier.pictureInPictureSourceRectHint). No actions of the app's, said
// so: the window's play / pause then come from the media session (MediaSessionEffect), as Android's guidance has it —
// and Android keeps the actions set before (setPictureInPictureParams copies only what is set: the app window's
// toggle, shown with the icon it had then, would stay).
fun pipParams(autoEnter: Boolean): PictureInPictureParams =
    PictureInPictureParams.Builder().setAspectRatio(Rational(16, 9)).setAutoEnterEnabled(autoEnter)
        .setActions(emptyList()).build()

// Picture-in-picture: the video alone, filling the small window; the system's media controls (the window's play /
// pause too, Android's from the media session) drive it.
@Kompozable
fun PipVideo(playerState: VideoPlayerState) {
    MediaSessionEffect(playerState.playback)
    VideoPlayerSurface(playerState = playerState,
                       modifier = Modifier.fillMaxSize().background(Color.Black).testTag("pip-video"))
}

// Picture-in-picture without a video (the app's window made small): the app's name and the screen it is on, in a
// card filling the small window — one line each, cut short rather than wrapped.
@Kompozable
fun PipAppCard(screen: String) {
    Surface(modifier = Modifier.fillMaxSize().testTag("pip-app"), color = MaterialTheme.colorScheme.primaryContainer,
            contentColor = MaterialTheme.colorScheme.onPrimaryContainer) {
        Column(modifier = Modifier.fillMaxSize().padding(12.dp), verticalArrangement = Arrangement.Center,
               horizontalAlignment = Alignment.CenterHorizontally) {
            Text("KompozR", style = MaterialTheme.typography.titleLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(screen, style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text("Resim içinde resim", style = MaterialTheme.typography.labelSmall, maxLines = 1,
                 overflow = TextOverflow.Ellipsis)
        }
    }
}

// The video picture-in-picture showed, until the activity is resumed or stopped after it.
class PipShown {
    var playerState: VideoPlayerState? = null
}

// Picture-in-picture's window closed by its X pauses its video, as Android's guidance does: the activity is stopped
// while in picture-in-picture, or just out of it before it is resumed (whichever Android tells first); back to full
// screen (resumed) it plays on. Composed at the app's root, as long as the app is.
@Kompozable
fun PauseWhenPipClosed(inPip: Boolean, pipVideo: PipVideoHolder) {
    val shown = remember { PipShown() }
    val activity = LocalActivity.current
    val video = if (inPip) pipVideo.playerState else null
    SideEffect { if (video != null) shown.playerState = video }
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) {
        shown.playerState?.pause()
        shown.playerState = null
    }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) {
        if (activity?.isInPictureInPictureMode != true) shown.playerState = null
    }
}

@Kompozable
fun VideoPlayerSection() {
    val playerState = viewModel<VideoViewModel>().playerState
    // The one picture-in-picture shows; as the user leaves the app while it plays, picture-in-picture by itself
    // (Android's pattern: auto-enter kept as isPlaying changes), not with it paused nor from another screen.
    val pipVideo = LocalPipVideo.current
    val activity = LocalActivity.current
    SideEffect { pipVideo.playerState = playerState }
    val playing = playerState.isPlaying
    LaunchedEffect(activity, playing) {
        activity?.setPictureInPictureParams(pipParams(playing))
    }
    DisposableEffect(activity, playerState) {
        onDispose {
            // (gone for picture-in-picture: the app shows it alone there; gone otherwise: paused, not entering it)
            if (activity?.isInPictureInPictureMode != true) {
                activity?.setPictureInPictureParams(pipParams(false))
                playerState.pause()
                pipVideo.playerState = null
            }
        }
    }
    // (the system's media controls show this player while the section is composed)
    MediaSessionEffect(playerState.playback)
    val openVideo = rememberFilePickerLauncher(type = FileKitType.Video) { file ->
        if (file != null) playerState.openFile(file)
    }
    Section("Video oynatıcı (Nucleus media-player)") {
        VideoPlayerSurface(
            playerState = playerState,
            modifier = Modifier.fillMaxWidth().aspectRatio(16f / 9f).background(Color.Black).pictureInPictureSourceRectHint(),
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
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            listOf(0.5f, 1f, 1.5f, 2f).forEach { speed ->
                FilterChip(selected = playerState.playbackSpeed == speed, onClick = { playerState.playbackSpeed = speed },
                           label = { Text("${speed}x") })
            }
        }
        VideoEffectsControls(playerState)
        AudioEffectsControls(playerState)
        val audioTracks = playerState.tracks.filter { it.type == TrackType.AUDIO }
        if (audioTracks.size > 1) {
            FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("Ses:", modifier = Modifier.align(Alignment.CenterVertically))
                audioTracks.forEach { track ->
                    FilterChip(selected = track.selected, enabled = track.playable, onClick = { playerState.selectTrack(track) },
                               label = { Text(track.label ?: track.language ?: track.id) })
                }
            }
        }
        val textTracks = playerState.tracks.filter { it.type == TrackType.TEXT }
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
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
        // (where there is an engine: headless has none)
        if (hasPlaybackEngine()) {
            StreamControls(playerState)
        }
        OutlinedButton(onClick = { openVideo.launch() }) { Text("Video aç…") }
        // (the activity goes to a small window of its own, the video alone in it: ShowcaseApp — Android's, and a
        // desktop's or the web's where the platform has it: stage 19)
        if ((activity?.maxNumPictureInPictureActions ?: 0) > 0) {
            OutlinedButton(onClick = { activity?.enterPictureInPictureMode(pipParams(playing)) }) { Text("Resim içinde resim") }
        }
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

// Nucleus's AudioPlayer: a bundled tune of three seconds (C, E, G and C again), played looped, paused, stopped; its
// state, position and duration as the live state reads them; its volume and its rate.
@Kompozable
fun AudioPlayerSection() {
    val live = rememberAudioPlayerLiveState()
    val player = live.player
    val tune = remember { Res.getUri("files/audio/ezgi.${audioExtension()}") }
    // The player's library for the system's media browsers (Android Auto, Wear OS, the system's resumption; on
    // Android alone): the tune and the two clips' sound under a cover, what a browser picks played here, from it on.
    val library = remember {
        val cover = Res.getUri("drawable/landscape.png")
        LibraryItem("kompoz", "KompozR", browsableStyle = LibraryContentStyle.GRID, children = listOf(
            LibraryItem("ezgiler", "Ezgiler", artworkUri = cover, playableStyle = LibraryContentStyle.LIST, children = listOf(
                LibraryItem("ezgi", "Ezgi", artist = "KompozR", artworkUri = cover, uri = tune),
                LibraryItem("ornek-1", "Renk çubukları", artist = "KompozR", groupTitle = "Klipler",
                            uri = Res.getUri("files/video/ornek-1.${clipExtension()}")),
                LibraryItem("ornek-2", "Top", artist = "KompozR", groupTitle = "Klipler",
                            uri = Res.getUri("files/video/ornek-2.${clipExtension()}")),
            )),
        ))
    }
    // (Android alone: there the library's items play here, shown in the session; on the desktop the media center
    // is one per app and stays the video player's)
    if (onAndroid) {
        MediaSessionEffect(player.playback)
        MediaLibraryEffect(library) { request -> player.play(request.mediaItems(), startIndex = request.startIndex) }
    }
    Section("Ses oynatıcı (Nucleus audio-player)") {
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = {
                when (live.state) {
                    AudioPlayerState.PLAYING -> player.pause()
                    AudioPlayerState.IDLE -> player.play(tune, loop = true)
                    else -> player.play()
                }
            }) {
                Icon(if (live.state == AudioPlayerState.PLAYING) Icons.Filled.Pause else Icons.Filled.PlayArrow,
                     contentDescription = if (live.state == AudioPlayerState.PLAYING) "Duraklat" else "Çal")
            }
            IconButton(onClick = { player.stop() }) {
                Icon(Icons.Filled.Stop, contentDescription = "Durdur")
            }
            Text("Ezgi · ${live.state} · ${live.position / 1000} / ${live.duration / 1000} sn",
                 style = MaterialTheme.typography.bodyMedium)
        }
        Text("Ses: ${(live.volume * 100).toInt()}%", style = MaterialTheme.typography.bodySmall)
        Slider(value = live.volume, onValueChange = { player.setVolume(it) })
        FlowRow(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            listOf(0.5f, 1f, 2f).forEach { rate ->
                FilterChip(selected = player.rate == rate, onClick = { player.setRate(rate) }, label = { Text("${rate}x") })
            }
        }
        val error = player.error
        if (error != null) {
            Text("Çalınamadı: $error", color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
        }
    }
}

// (stage 19) Picture-in-picture on a desktop and the web, with Android's API: the activity's window becomes a small
// window above the others — KompozR draws its controls over it as the pointer comes (close, back to the app, the
// parameters' actions: here play and pause), it moves with a drag and resizes from its edges at its aspect ratio —,
// entered by itself as the window is minimized when the parameters say so; on the web the browser's own
// picture-in-picture window (Document Picture-in-Picture: Chromium's). And the video's own picture-in-picture
// (macOS's AVKit, a browser's; elsewhere the activity's, its controls then the media session's): the system's window
// showing the video alone, once the player allows it. A compact player of the video section's (the same one, its
// ViewModel's, the bundled clips loaded) shows here, so both can be tried with a video from this section alone; the
// window's picture-in-picture shows it alone (ShowcaseApp), as the video section's does.
@Kompozable
fun PictureInPictureSection() {
    val playerState = viewModel<VideoViewModel>().playerState
    val activity = LocalActivity.current
    // (the video picture-in-picture shows: this player while the section is composed; gone otherwise, paused, as the
    // video section leaves it)
    val pipVideo = LocalPipVideo.current
    SideEffect { pipVideo.playerState = playerState }
    DisposableEffect(activity, playerState) {
        onDispose {
            if (activity?.isInPictureInPictureMode != true) {
                playerState.pause()
                pipVideo.playerState = null
            }
        }
    }
    val windowPip = (activity?.maxNumPictureInPictureActions ?: 0) > 0
    var autoEnter by rememberSaveable { mutableStateOf(false) }
    var asked by remember { mutableStateOf("") }
    val scope = rememberCoroutineScope()
    val params = {
        val playing = playerState.isPlaying
        val toggle = RemoteAction(DrawableIcon.createWithResource("android", if (playing) "ic_media_pause" else "ic_media_play"),
                                  if (playing) "Duraklat" else "Oynat", "Videoyu oynat ya da duraklat") {
            if (playerState.isPlaying) playerState.pause() else playerState.play()
        }
        // (On Android the small window shows the app's card, not the video: no button for a video it doesn't show.)
        PictureInPictureParams.Builder().setAspectRatio(Rational(16, 9)).setAutoEnterEnabled(autoEnter)
            .setActions(if (onAndroid) emptyList() else listOf(toggle)).build()
    }
    LaunchedEffect(activity, autoEnter, playerState.isPlaying) {
        if (windowPip && !onAndroid) activity?.setPictureInPictureParams(params())
    }
    Section("Resim içinde resim (masaüstü ve web)") {
        // The compact player: the picture at 16:9 (where the window's picture-in-picture grows from), play / pause, the
        // clip and its times.
        VideoPlayerSurface(
            playerState = playerState,
            modifier = Modifier.fillMaxWidth().aspectRatio(16f / 9f).background(Color.Black).pictureInPictureSourceRectHint()
                .testTag("pip-section-video"),
        )
        Row(verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = { if (playerState.isPlaying) playerState.pause() else playerState.play() }) {
                Icon(if (playerState.isPlaying) Icons.Filled.Pause else Icons.Filled.PlayArrow,
                     contentDescription = if (playerState.isPlaying) "Duraklat" else "Oynat")
            }
            val item = playerState.playlist.getOrNull(playerState.currentIndex)
            Text("${item?.title ?: playerState.metadata.title ?: ""} · ${playerState.positionText} / ${playerState.durationText}",
                 style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Text(if (windowPip) "Uygulamanın penceresi küçük bir pencere olur: diğerlerinin üstünde, sürüklenir, kenarlarından " +
                 "16:9 kalarak büyür; düğmeleri fare üstüne gelince görünür."
             else "Bu platformda uygulamanın penceresi resim içinde resim olamıyor.",
             style = MaterialTheme.typography.bodySmall)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Switch(checked = autoEnter, enabled = windowPip, onCheckedChange = { autoEnter = it })
            Text("Simge durumuna küçültülünce kendiliğinden")
        }
        Button(enabled = windowPip, onClick = { activity?.enterPictureInPictureMode(params()) }) {
            Text("Pencereyi resim içinde resim yap")
        }
        HorizontalDivider()
        Text("Videonun kendi penceresi: " + (if (playerState.isPipSupported) "var" else "yok") +
                 (if (playerState.isPipActive) " · açık" else ""),
             style = MaterialTheme.typography.bodySmall)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Switch(checked = playerState.isPipEnabled, onCheckedChange = { playerState.isPipEnabled = it })
            Text("Videonun resim içinde resmine izin ver")
        }
        OutlinedButton(enabled = playerState.isPipSupported, onClick = {
            scope.launch {
                asked = when (playerState.enterPip()) {
                    PipResult.Success -> "Açıldı"
                    PipResult.NotSupported -> "Bu platformda yok"
                    PipResult.NotEnabled -> "Önce izin verin"
                    PipResult.NotPossible -> "Şu an olmuyor"
                }
            }
        }) { Text("Videoyu resim içinde resim yap") }
        if (asked.isNotEmpty()) Text(asked, style = MaterialTheme.typography.bodySmall)
    }
}
