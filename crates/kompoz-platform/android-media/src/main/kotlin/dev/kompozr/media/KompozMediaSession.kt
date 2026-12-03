package dev.kompozr.media

import android.content.ContentResolver
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import java.net.HttpURLConnection
import java.net.URL

/**
 * The system's media session of one KompozR player on Android (kompoz-platform's android/media_session.rs,
 * kompoz-media-session's platform session; Nucleus's AndroidMediaSession): a framework [MediaSession] — what the
 * media notification, the lock screen, headsets, Bluetooth and the quick settings' media controls see — showing the
 * common state, its callbacks sent back as this class's native with the session's id, on the main looper (KompozR's
 * UI thread).
 *
 * The framework's session rather than Media3's: Media3's session module wraps this very class, and the one in the
 * Gradle cache is of another Media3 version than the player's (Media3's modules must share one version). The media
 * notification and the playback going on in the background are [KompozPlaybackService]'s (declared by this module's
 * manifest, merged into the app's).
 *
 * Text crosses as UTF-8 `byte[]` (null: none).
 */
internal class KompozMediaSession private constructor(
    private val id: Long,
    context: Context,
) {
    private val context = context.applicationContext
    private val main = Handler(Looper.getMainLooper())
    val session = MediaSession(this.context, "kompoz-media-session")
    private var released = false

    /** What is shown (the notification reads it). */
    var title: String? = null
        private set
    var artist: String? = null
        private set
    var artwork: Bitmap? = null
        private set
    var playing = false
        private set
    var hasNext = false
        private set
    var hasPrevious = false
        private set
    private var artworkUri: String? = null
    private var duration = 0L

    init {
        session.setCallback(
            object : MediaSession.Callback() {
                override fun onPlay() = command(PLAY, 0)

                override fun onPause() = command(PAUSE, 0)

                override fun onStop() = command(STOP, 0)

                override fun onSkipToNext() = command(NEXT, 0)

                override fun onSkipToPrevious() = command(PREVIOUS, 0)

                override fun onSeekTo(pos: Long) = command(SEEK_TO, pos.coerceAtLeast(0))

                override fun onFastForward() = command(SEEK_BY, SKIP_MS)

                override fun onRewind() = command(SEEK_BY, -SKIP_MS)
            },
            main,
        )
        session.isActive = true
        current = this
    }

    private fun command(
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
        this.title = title?.toString(Charsets.UTF_8)
        this.artist = artist?.toString(Charsets.UTF_8)
        this.playing = playing
        this.hasNext = hasNext
        this.hasPrevious = hasPrevious
        val uri = artwork?.toString(Charsets.UTF_8)
        if (uri != artworkUri) {
            artworkUri = uri
            this.artwork = null
            if (uri != null) loadArtwork(uri)
        }
        duration = durationMs
        publishMetadata()
        var actions =
            PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or
                PlaybackState.ACTION_STOP or PlaybackState.ACTION_FAST_FORWARD or PlaybackState.ACTION_REWIND or
                // (the previous item, or the start of this one: always there, as Nucleus's)
                PlaybackState.ACTION_SKIP_TO_PREVIOUS
        if (durationMs > 0) actions = actions or PlaybackState.ACTION_SEEK_TO
        if (hasNext) actions = actions or PlaybackState.ACTION_SKIP_TO_NEXT
        session.setPlaybackState(
            PlaybackState
                .Builder()
                .setActions(actions)
                .setState(
                    if (playing) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED,
                    positionMs,
                    if (playing) 1f else 0f,
                    SystemClock.elapsedRealtime(),
                ).build(),
        )
        KompozPlaybackService.update(context)
    }

    private fun publishMetadata() {
        val builder =
            MediaMetadata
                .Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, title)
                .putString(MediaMetadata.METADATA_KEY_DISPLAY_TITLE, title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
                .putLong(MediaMetadata.METADATA_KEY_DURATION, if (duration > 0) duration else -1)
        artworkUri?.let { builder.putString(MediaMetadata.METADATA_KEY_ART_URI, it) }
        artwork?.let { builder.putBitmap(MediaMetadata.METADATA_KEY_ART, it) }
        session.setMetadata(builder.build())
    }

    /** The artwork's picture, read on a thread of its own (a URL, a file, a content:// URI), shown when it comes. */
    private fun loadArtwork(uri: String) {
        Thread({
            val bitmap = runCatching { readBitmap(uri) }.getOrNull()
            main.post {
                if (!released && artworkUri == uri && bitmap != null) {
                    artwork = bitmap
                    publishMetadata()
                    KompozPlaybackService.update(context)
                }
            }
        }, "kompoz-media-artwork").start()
    }

    private fun readBitmap(uri: String): Bitmap? {
        val parsed = Uri.parse(uri)
        val options = BitmapFactory.Options().apply { inSampleSize = 1 }
        return when (parsed.scheme) {
            "http", "https" -> {
                val connection = URL(uri).openConnection() as HttpURLConnection
                connection.connectTimeout = NETWORK_TIMEOUT_MS
                connection.readTimeout = NETWORK_TIMEOUT_MS
                try {
                    connection.inputStream.use { BitmapFactory.decodeStream(it, null, options) }
                } finally {
                    connection.disconnect()
                }
            }
            ContentResolver.SCHEME_CONTENT, ContentResolver.SCHEME_FILE, ContentResolver.SCHEME_ANDROID_RESOURCE ->
                context.contentResolver.openInputStream(parsed)?.use { BitmapFactory.decodeStream(it, null, options) }
            else -> BitmapFactory.decodeFile(uri, options)
        }
    }

    /** Unregisters the session; nothing is sent afterwards. */
    fun release() {
        if (released) return
        released = true
        session.isActive = false
        session.release()
        if (current === this) current = null
        KompozPlaybackService.update(context)
    }

    /**
     * Acts as the system's controls would, through the session's controller (a check's: the showcase's media check),
     * the command going through the system's media session service and back to the callbacks; what the system's side
     * sees then: "title\tartist\tstate\tposition\tduration\tactions", UTF-8.
     */
    fun control(command: Int, value: Long): ByteArray {
        val controls = session.controller.transportControls
        when (command) {
            PLAY -> controls.play()
            PAUSE -> controls.pause()
            STOP -> controls.stop()
            NEXT -> controls.skipToNext()
            PREVIOUS -> controls.skipToPrevious()
            SEEK_TO -> controls.seekTo(value)
            SEEK_BY -> if (value >= 0) controls.fastForward() else controls.rewind()
        }
        val metadata = session.controller.metadata
        val state = session.controller.playbackState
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
        private const val SKIP_MS = 10_000L
        private const val NETWORK_TIMEOUT_MS = 10_000

        /** The application's context (the activity's, given as it is created). */
        @Volatile private var context: Context? = null

        /** The session the playback service shows (the latest one's: one per app, as Nucleus's). */
        @Volatile
        var current: KompozMediaSession? = null
            private set

        /** The context the sessions are made with (the native side gives the activity as the app is created). */
        @JvmStatic
        fun attach(activity: Context) {
            context = activity.applicationContext
            KompozPlaybackService.createChannel(activity.applicationContext)
        }

        /** A session for the native session `id`; null without a context. */
        @JvmStatic
        fun create(id: Long): KompozMediaSession? = context?.let { KompozMediaSession(id, it) }

        @JvmStatic
        external fun nativeCommand(
            id: Long,
            command: Int,
            value: Long,
        )
    }
}
