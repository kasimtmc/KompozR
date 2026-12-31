package dev.kompozr.media.session.media3

import android.content.Context
import android.media.MediaMetadata
import android.media.session.MediaController
import android.net.Uri
import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.common.SimpleBasePlayer
import androidx.media3.common.util.UnstableApi
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import androidx.media3.common.MediaMetadata as Media3Metadata

/**
 * The system's media session of one KompozR player on Android (kompoz-media-session's android/session.rs,
 * kompoz-media-session's platform session; Nucleus's AndroidMediaSession): the player's state shown by the app's
 * Media3 session ([KompozMediaLibrary]'s, through [KompozSessionPlayer]) — what the media notification, the lock
 * screen, headsets, Bluetooth, Android Auto and the quick settings' media controls see —, its commands sent back as
 * this class's native with the session's id, on the main looper (KompozR's UI thread). One binding shown at a time:
 * the latest one's, as Nucleus's.
 *
 * Text crosses as UTF-8 `byte[]` (null: none).
 */
@OptIn(UnstableApi::class)
internal class KompozMediaSession private constructor(
    private val id: Long,
    private val context: Context,
) {
    private var released = false

    /** What it showed last (shown again when a later binding goes). */
    var shown: KompozSessionPlayer.Shown? = null

    init {
        KompozMediaLibrary.bind(this)
    }

    fun command(
        command: Int,
        value: Long,
    ) {
        if (!released) nativeCommand(id, command, value)
    }

    /** Shows the player's state: its item, whether it plays, where it stands, what it can go to. */
    @Suppress("LongParameterList")
    fun show(
        title: ByteArray?,
        artist: ByteArray?,
        artwork: ByteArray?,
        playing: Boolean,
        positionMs: Long,
        durationMs: Long,
        hasNext: Boolean,
        hasPrevious: Boolean,
    ) {
        if (released) return
        val state =
            KompozSessionPlayer.Shown(
                title = title?.toString(Charsets.UTF_8),
                artist = artist?.toString(Charsets.UTF_8),
                artwork = artwork?.toString(Charsets.UTF_8)?.let { KompozArtworkProvider.uriOf(context, it).toString() },
                playing = playing,
                positionMs = positionMs,
                durationMs = durationMs,
                hasNext = hasNext,
                hasPrevious = hasPrevious,
            )
        KompozMediaLibrary.show(this, state)
    }

    /** No longer shown; nothing is sent afterwards. */
    fun release() {
        if (released) return
        released = true
        KompozMediaLibrary.unbind(this)
    }

    /**
     * Acts as the system's controls would (a check's: the showcase's media check): through a framework
     * [MediaController] of the session's platform token — the system's media session service, Media3's session and
     * back to the callbacks —, then what the system's side sees: "title\tartist\tstate\tposition\tduration\tactions",
     * UTF-8 (PlaybackState's state and actions).
     */
    fun control(
        command: Int,
        value: Long,
    ): ByteArray {
        val controller = MediaController(context, KompozMediaLibrary.ensureSession().platformToken)
        val controls = controller.transportControls
        when (command) {
            PLAY -> controls.play()
            PAUSE -> controls.pause()
            STOP -> controls.stop()
            NEXT -> controls.skipToNext()
            PREVIOUS -> controls.skipToPrevious()
            SEEK_TO -> controls.seekTo(value)
            SEEK_BY -> if (value >= 0) controls.fastForward() else controls.rewind()
        }
        val metadata = controller.metadata
        val state = controller.playbackState
        return listOf(
            metadata?.getString(MediaMetadata.METADATA_KEY_TITLE).orEmpty(),
            metadata?.getString(MediaMetadata.METADATA_KEY_ARTIST).orEmpty(),
            state?.state ?: -1,
            state?.position ?: -1,
            metadata?.getLong(MediaMetadata.METADATA_KEY_DURATION) ?: -1,
            state?.actions ?: 0,
        ).joinToString("\t").toByteArray(Charsets.UTF_8)
    }

    companion object {
        // The commands, as the native side reads them.
        const val PLAY = 0
        const val PAUSE = 1
        const val STOP = 2
        const val NEXT = 3
        const val PREVIOUS = 4
        const val SEEK_TO = 5
        const val SEEK_BY = 6
        const val NO_COMMAND = -1

        /** The context the sessions are made with (the native side gives the activity as the app is created). */
        @JvmStatic
        fun attach(activity: Context) {
            KompozMediaLibrary.attach(activity)
        }

        /** A session for the native session `id`; null without a context. */
        @JvmStatic
        fun create(id: Long): KompozMediaSession? = KompozMediaLibrary.context?.let { KompozMediaSession(id, it) }

        @JvmStatic
        external fun nativeCommand(
            id: Long,
            command: Int,
            value: Long,
        )
    }
}

/**
 * The player Media3's session sees while the app is there (Nucleus's SessionPlayer): the bound playback's state as a
 * playlist of three items at most (previous, current, next: the controls show next and previous only when there is
 * one), its commands sent to the binding; the items a browser asks to play sent to the app ([requested]), shown as
 * loading until the app's playback shows them.
 */
@OptIn(UnstableApi::class)
internal class KompozSessionPlayer(
    private val requested: (List<MediaItem>, Int) -> MediaItem?,
    private val seekMs: Long,
) : SimpleBasePlayer(Looper.getMainLooper()) {
    /** What the bound playback shows (kompoz-media-session's SessionState). */
    data class Shown(
        val title: String?,
        val artist: String?,
        val artwork: String?,
        val playing: Boolean,
        val positionMs: Long,
        val durationMs: Long,
        val hasNext: Boolean,
        val hasPrevious: Boolean,
    )

    private var shown: Shown? = null

    /** A browser's item, asked of the app, not shown by it yet. */
    private var pending: MediaItem? = null

    /** The library's id of the item shown (a browser's item as it plays: Android Auto marks it). */
    private var shownId: String? = null

    fun show(state: Shown) {
        val pending = pending
        if (pending != null && state.title != null) {
            // (the app shows what it was asked: the browser's item it is)
            shownId = pending.mediaId.takeIf { state.title == pending.mediaMetadata.title?.toString() }
            this.pending = null
        } else if (shownId != null && state.title != shown?.title) {
            shownId = null
        }
        shown = state
        invalidateState()
    }

    /** Nothing bound: nothing shown. */
    fun clear() {
        shown = null
        pending = null
        shownId = null
        invalidateState()
    }

    private val currentIndex: Int get() = if (shown?.hasPrevious == true) 1 else 0

    private fun command(
        command: Int,
        value: Long = 0,
    ) {
        KompozMediaLibrary.binding?.command(command, value)
    }

    override fun getState(): State {
        val s = shown
        val commands =
            Player.Commands
                .Builder()
                .addAll(
                    COMMAND_PLAY_PAUSE,
                    COMMAND_PREPARE,
                    COMMAND_STOP,
                    COMMAND_SET_MEDIA_ITEM,
                    COMMAND_CHANGE_MEDIA_ITEMS,
                    COMMAND_GET_CURRENT_MEDIA_ITEM,
                    COMMAND_GET_METADATA,
                    COMMAND_GET_TIMELINE,
                    COMMAND_RELEASE,
                )
        val builder = State.Builder().setSeekBackIncrementMs(seekMs).setSeekForwardIncrementMs(seekMs)
        val pending = pending
        if (s == null || (pending != null && s.title == null)) {
            if (pending == null) {
                return builder.setAvailableCommands(commands.build()).setPlaybackState(STATE_IDLE).build()
            }
            return builder
                .setAvailableCommands(commands.build())
                .setPlaylist(listOf(MediaItemData.Builder(pending.mediaId).setMediaItem(pending).build()))
                .setPlaybackState(STATE_BUFFERING)
                .setPlayWhenReady(true, PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST)
                .build()
        }
        commands.addAll(
            COMMAND_SEEK_BACK,
            COMMAND_SEEK_FORWARD,
            // (the previous item, or the start of this one: always there, as Nucleus's)
            COMMAND_SEEK_TO_PREVIOUS,
            COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM,
        )
        if (s.durationMs > 0) commands.add(COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM)
        if (s.hasNext) commands.addAll(COMMAND_SEEK_TO_NEXT, COMMAND_SEEK_TO_NEXT_MEDIA_ITEM)
        val items = mutableListOf<MediaItemData>()
        if (s.hasPrevious) items += placeholder("@kompoz/previous")
        val id = shownId ?: "@kompoz/current"
        val metadata =
            Media3Metadata
                .Builder()
                .setTitle(s.title)
                .setArtist(s.artist)
                .apply { s.artwork?.let { setArtworkUri(Uri.parse(it)) } }
                .build()
        items +=
            MediaItemData
                .Builder(id)
                .setMediaItem(MediaItem.Builder().setMediaId(id).setMediaMetadata(metadata).build())
                .setDurationUs(if (s.durationMs > 0) s.durationMs * US_PER_MS else C.TIME_UNSET)
                .setIsSeekable(s.durationMs > 0)
                .build()
        if (s.hasNext) items += placeholder("@kompoz/next")
        return builder
            .setAvailableCommands(commands.build())
            .setPlaylist(items)
            .setCurrentMediaItemIndex(currentIndex)
            .setPlaybackState(STATE_READY)
            .setPlayWhenReady(s.playing, PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST)
            // (moving on by itself between the app's updates, as the playback does)
            .setContentPositionMs(PositionSupplier.getExtrapolating(s.positionMs, if (s.playing) 1f else 0f))
            .build()
    }

    private fun placeholder(id: String): MediaItemData =
        MediaItemData.Builder(id).setMediaItem(MediaItem.Builder().setMediaId(id).build()).build()

    override fun handleSetPlayWhenReady(playWhenReady: Boolean): ListenableFuture<*> {
        command(if (playWhenReady) KompozMediaSession.PLAY else KompozMediaSession.PAUSE)
        return Futures.immediateVoidFuture()
    }

    override fun handlePrepare(): ListenableFuture<*> = Futures.immediateVoidFuture()

    override fun handleStop(): ListenableFuture<*> {
        command(KompozMediaSession.STOP)
        return Futures.immediateVoidFuture()
    }

    override fun handleSeek(
        mediaItemIndex: Int,
        positionMs: Long,
        seekCommand: Int,
    ): ListenableFuture<*> {
        when {
            seekCommand == COMMAND_SEEK_BACK -> command(KompozMediaSession.SEEK_BY, -seekMs)
            seekCommand == COMMAND_SEEK_FORWARD -> command(KompozMediaSession.SEEK_BY, seekMs)
            mediaItemIndex > currentIndex -> command(KompozMediaSession.NEXT)
            mediaItemIndex < currentIndex -> command(KompozMediaSession.PREVIOUS)
            seekCommand == COMMAND_SEEK_TO_PREVIOUS -> command(KompozMediaSession.PREVIOUS)
            else -> command(KompozMediaSession.SEEK_TO, positionMs.coerceAtLeast(0))
        }
        return Futures.immediateVoidFuture()
    }

    /** A browser's items (the library's, resolved by the session's callback): asked of the app. */
    override fun handleSetMediaItems(
        mediaItems: MutableList<MediaItem>,
        startIndex: Int,
        startPositionMs: Long,
    ): ListenableFuture<*> {
        val start = if (startIndex == C.INDEX_UNSET) 0 else startIndex
        pending = requested(mediaItems, start)
        invalidateState()
        return Futures.immediateVoidFuture()
    }

    // (the app's playlist is the app's: a controller's edits of it aren't taken, the state shown stays the app's)

    override fun handleAddMediaItems(
        index: Int,
        mediaItems: MutableList<MediaItem>,
    ): ListenableFuture<*> = Futures.immediateVoidFuture()

    override fun handleRemoveMediaItems(
        fromIndex: Int,
        toIndex: Int,
    ): ListenableFuture<*> = Futures.immediateVoidFuture()

    override fun handleMoveMediaItems(
        fromIndex: Int,
        toIndex: Int,
        newIndex: Int,
    ): ListenableFuture<*> = Futures.immediateVoidFuture()

    override fun handleReplaceMediaItems(
        fromIndex: Int,
        toIndex: Int,
        mediaItems: MutableList<MediaItem>,
    ): ListenableFuture<*> = Futures.immediateVoidFuture()

    override fun handleRelease(): ListenableFuture<*> = Futures.immediateVoidFuture()

    private companion object {
        const val US_PER_MS = 1_000L
    }
}
