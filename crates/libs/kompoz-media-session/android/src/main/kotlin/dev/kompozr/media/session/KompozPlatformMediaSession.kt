package dev.kompozr.media.session

import android.content.ContentResolver
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.MediaMetadata
import android.media.session.MediaController
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import java.io.File
import java.security.MessageDigest
import java.util.concurrent.Executors

/**
 * The system's media session of one KompozR player on Android without AndroidX (stage 21; kompoz-media-session's
 * android/session.rs uses it where the app hasn't Media3's, `:kompoz-media-session-media3`): the player's state shown
 * by the framework's own [MediaSession] ([KompozPlatformSessions]) — what the lock screen, the quick settings' media
 * controls, headsets' and Bluetooth's buttons and the media notification ([KompozMediaPlaybackService]) see —, its
 * commands sent back as this class's native with the session's id, on the main looper (KompozR's UI thread). One
 * binding shown at a time: the latest one's. The same methods as Media3's KompozMediaSession: the native side calls
 * either.
 *
 * Text crosses as UTF-8 `byte[]` (null: none).
 */
internal class KompozPlatformMediaSession private constructor(
    private val id: Long,
    private val context: Context,
) {
    private var released = false

    init {
        KompozPlatformSessions.bind(this)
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
            KompozPlatformSessionRules.Shown(
                title = title?.toString(Charsets.UTF_8),
                artist = artist?.toString(Charsets.UTF_8),
                artwork = artwork?.toString(Charsets.UTF_8),
                playing = playing,
                positionMs = positionMs,
                durationMs = durationMs,
                hasNext = hasNext,
                hasPrevious = hasPrevious,
            )
        KompozPlatformSessions.show(this, state)
    }

    /** No longer shown; nothing is sent afterwards. */
    fun release() {
        if (released) return
        released = true
        KompozPlatformSessions.unbind(this)
    }

    /**
     * Acts as the system's controls would (a check's: the showcase's media check): through a [MediaController] of the
     * session's token — the system's media session service and back to the callbacks —, then what the system's side
     * sees: "title\tartist\tstate\tposition\tduration\tactions", UTF-8 (PlaybackState's state and actions).
     */
    fun control(
        command: Int,
        value: Long,
    ): ByteArray {
        val controller = MediaController(context, KompozPlatformSessions.session(context).sessionToken)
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
        // The commands, as the native side reads them (Media3's KompozMediaSession's).
        const val PLAY = 0
        const val PAUSE = 1
        const val STOP = 2
        const val NEXT = 3
        const val PREVIOUS = 4
        const val SEEK_TO = 5
        const val SEEK_BY = 6

        /** The context the sessions are made with (the native side gives the activity as the app is created). */
        @JvmStatic
        fun attach(activity: Context) {
            KompozPlatformSessions.context = activity.applicationContext
        }

        /** A session for the native session `id`; null without a context. */
        @JvmStatic
        fun create(id: Long): KompozPlatformMediaSession? =
            KompozPlatformSessions.context?.let { KompozPlatformMediaSession(id, it) }

        @JvmStatic
        external fun nativeCommand(
            id: Long,
            command: Int,
            value: Long,
        )

        /** `url`'s body written to the file `path` through the core HTTP layer (blocking): null once whole, else
         *  why not (kompoz-media-session's android/artwork.rs). */
        @JvmStatic
        external fun nativeDownload(
            url: String,
            path: String,
        ): String?
    }
}

/**
 * The process's one framework [MediaSession] and what it shows: the latest binding's state (an earlier binding's
 * shown again when a later one goes), its artwork read on a thread of its own (a URL's downloaded into the app's
 * cache once, through the core HTTP layer; a file's, a `content:` or `android.resource:` URI's read as they are) and
 * scaled down; the controls' commands sent to the latest binding. Main thread only.
 */
internal object KompozPlatformSessions {
    var context: Context? = null

    private var session: MediaSession? = null
    private val bindings = mutableListOf<KompozPlatformMediaSession>()
    private val shownBy = HashMap<KompozPlatformMediaSession, KompozPlatformSessionRules.Shown>()

    /** What is shown now (none: no binding). */
    var shown: KompozPlatformSessionRules.Shown? = null
        private set

    /** The artwork read last: its URI as the app gave it, its picture (null: none could be read). */
    private var art: Pair<String, Bitmap?>? = null
    private var loading: String? = null
    private val loader = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())

    val binding: KompozPlatformMediaSession? get() = bindings.lastOrNull()

    /** The picture of what is shown, once read. */
    val artwork: Bitmap? get() = art?.takeIf { it.first == shown?.artwork }?.second

    fun session(context: Context): MediaSession =
        session ?: MediaSession(context, "KompozR").also {
            it.setCallback(Callback, main)
            session = it
        }

    fun bind(binding: KompozPlatformMediaSession) {
        bindings += binding
    }

    fun unbind(binding: KompozPlatformMediaSession) {
        bindings -= binding
        shownBy.remove(binding)
        val top = this.binding
        val again = top?.let { shownBy[it] }
        when {
            top == null -> clear()
            again != null -> publish(again)
        }
    }

    fun show(
        binding: KompozPlatformMediaSession,
        state: KompozPlatformSessionRules.Shown,
    ) {
        shownBy[binding] = state
        if (binding === this.binding) publish(state)
    }

    /** A command of the system's controls (the session's callback, the notification's buttons). */
    fun command(
        command: Int,
        value: Long = 0,
    ) {
        binding?.command(command, value)
    }

    private fun publish(state: KompozPlatformSessionRules.Shown) {
        val context = context ?: return
        val session = session(context)
        shown = state
        val metadata =
            MediaMetadata
                .Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, state.title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, state.artist)
                .putLong(MediaMetadata.METADATA_KEY_DURATION, if (state.durationMs > 0) state.durationMs else -1)
        load(context, state.artwork)?.let { metadata.putBitmap(MediaMetadata.METADATA_KEY_ART, it) }
        session.setMetadata(metadata.build())
        session.setPlaybackState(
            PlaybackState
                .Builder()
                .setActions(KompozPlatformSessionRules.actions(state))
                .setState(
                    if (state.playing) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED,
                    state.positionMs,
                    if (state.playing) 1f else 0f,
                    SystemClock.elapsedRealtime(),
                ).build(),
        )
        session.isActive = true
        KompozMediaPlaybackService.update(context, state, session.sessionToken)
    }

    private fun clear() {
        shown = null
        session?.let {
            it.isActive = false
            it.release()
        }
        session = null
        context?.let { KompozMediaPlaybackService.stop(it) }
    }

    /** `uri`'s picture if read already; else read on the loader's thread, shown again once it is. */
    private fun load(
        context: Context,
        uri: String?,
    ): Bitmap? {
        if (uri == null) return null
        art?.takeIf { it.first == uri }?.let { return it.second }
        if (loading == uri) return null
        loading = uri
        loader.execute {
            val picture = runCatching { read(context, uri) }.getOrNull()
            main.post {
                if (loading == uri) loading = null
                art = uri to picture
                shown?.takeIf { it.artwork == uri }?.let { publish(it) }
            }
        }
        return null
    }

    private fun read(
        context: Context,
        uri: String,
    ): Bitmap? {
        val parsed = Uri.parse(uri)
        // (a URL's: the file downloaded; a URI's of the content resolver's: read through it; else a path)
        val file: File? =
            when (parsed.scheme) {
                "http", "https" -> download(context, uri) ?: return null
                ContentResolver.SCHEME_CONTENT, ContentResolver.SCHEME_ANDROID_RESOURCE, ContentResolver.SCHEME_FILE ->
                    null
                else -> File(uri)
            }
        val open = { file?.inputStream() ?: context.contentResolver.openInputStream(parsed) }
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        open()?.use { BitmapFactory.decodeStream(it, null, bounds) }
        val options =
            BitmapFactory.Options().apply {
                inSampleSize = KompozPlatformSessionRules.sampleSize(bounds.outWidth, bounds.outHeight, ART_SIZE)
            }
        return open()?.use { BitmapFactory.decodeStream(it, null, options) }
    }

    /** A URL's picture in the cache, downloaded the first time (a temporary file renamed once whole). */
    private fun download(
        context: Context,
        url: String,
    ): File? {
        val key =
            MessageDigest
                .getInstance("SHA-256")
                .digest(url.toByteArray(Charsets.UTF_8))
                .joinToString("") { "%02x".format(it) }
        val file = File(context.cacheDir, "kompoz-artwork/$key")
        if (file.isFile) return file
        file.parentFile?.mkdirs()
        val part = File(file.path + ".part")
        val failed = KompozPlatformMediaSession.nativeDownload(url, part.path)
        if (failed != null || !part.renameTo(file)) {
            part.delete()
            return null
        }
        return file
    }

    /** The system's controls' commands: to the latest binding. */
    private object Callback : MediaSession.Callback() {
        override fun onPlay() = command(KompozPlatformMediaSession.PLAY)

        override fun onPause() = command(KompozPlatformMediaSession.PAUSE)

        override fun onStop() = command(KompozPlatformMediaSession.STOP)

        override fun onSkipToNext() = command(KompozPlatformMediaSession.NEXT)

        override fun onSkipToPrevious() = command(KompozPlatformMediaSession.PREVIOUS)

        override fun onSeekTo(pos: Long) = command(KompozPlatformMediaSession.SEEK_TO, pos.coerceAtLeast(0))

        override fun onFastForward() = command(KompozPlatformMediaSession.SEEK_BY, KompozPlatformSessionRules.SEEK_MS)

        override fun onRewind() = command(KompozPlatformMediaSession.SEEK_BY, -KompozPlatformSessionRules.SEEK_MS)
    }

    /** The longest side of the artwork kept (the lock screen's and the notification's pictures are smaller). */
    private const val ART_SIZE = 1024
}

/** What the framework session shows, decided in plain Kotlin (tested on the host: `testDebugUnitTest`). */
internal object KompozPlatformSessionRules {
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

    /** How far the controls' fast forward and rewind go (Media3's session's step). */
    const val SEEK_MS = 10_000L

    /**
     * The actions the system's controls offer (PlaybackState's bits): play, pause, stop, fast forward, rewind and
     * previous (the previous item, or the start of this one: always there, as Nucleus's); seeking where the item has
     * a length; next where there is one.
     */
    fun actions(state: Shown): Long {
        var actions =
            PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or
                PlaybackState.ACTION_STOP or PlaybackState.ACTION_REWIND or PlaybackState.ACTION_FAST_FORWARD or
                PlaybackState.ACTION_SKIP_TO_PREVIOUS
        if (state.durationMs > 0) actions = actions or PlaybackState.ACTION_SEEK_TO
        if (state.hasNext) actions = actions or PlaybackState.ACTION_SKIP_TO_NEXT
        return actions
    }

    /** BitmapFactory's sample size: the largest power of two that leaves the longest side at least `max`. */
    fun sampleSize(
        width: Int,
        height: Int,
        max: Int,
    ): Int {
        var size = 1
        while (maxOf(width, height) / (size * 2) >= max) size *= 2
        return size
    }

    /** The notification's buttons (their commands, in order): previous, play or pause, next where there is one. */
    fun buttons(state: Shown): List<Int> =
        listOfNotNull(
            KompozPlatformMediaSession.PREVIOUS,
            if (state.playing) KompozPlatformMediaSession.PAUSE else KompozPlatformMediaSession.PLAY,
            KompozPlatformMediaSession.NEXT.takeIf { state.hasNext },
        )
}
