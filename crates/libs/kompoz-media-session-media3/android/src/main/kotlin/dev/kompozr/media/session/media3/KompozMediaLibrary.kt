package dev.kompozr.media.session.media3

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.annotation.OptIn
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.session.LibraryResult
import androidx.media3.session.MediaConstants
import androidx.media3.session.MediaLibraryService.LibraryParams
import androidx.media3.session.MediaLibraryService.MediaLibrarySession
import androidx.media3.session.MediaSession
import androidx.media3.session.SessionError
import com.google.common.collect.ImmutableList
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import org.json.JSONObject
import java.io.File

/**
 * The app's one media session and its browsable library (kompoz-media-session's session and library, its
 * android/session.rs and library.rs): a Media3 [MediaLibrarySession] — what the media
 * notification, the lock screen, headsets, Bluetooth, Android Auto, Wear OS and the system's playback resumption
 * see — published by [KompozPlaybackService].
 *
 * One session for the process, its player switched as the app comes and goes (so that a browser's connection stays
 * through it):
 * - while the app is there (a playback bound to the session: [KompozMediaSession]; or a library shown:
 *   `MediaLibraryEffect`), [KompozSessionPlayer] — the app's own player as the system sees it, the commands and the
 *   items a browser asks to play sent back to the app;
 * - otherwise (the app's process started by a browser — Android Auto with the phone in a pocket — or the app gone
 *   from the screen) an ExoPlayer of the service's own, playing the library the app showed last, kept on disk.
 *
 * Every call is made on the main thread (KompozR's UI thread).
 */
@OptIn(UnstableApi::class)
internal object KompozMediaLibrary {
    private const val TAG = "kompoz"
    private const val SESSION_ID = "kompoz-media"

    /** The root of the recently played (the system's playback resumption asks for it). */
    const val RECENT_ROOT = "@kompoz/recent"
    private const val EMPTY_ROOT = "@kompoz/root"

    /** Android Auto's key: the library can be searched. */
    private const val SEARCH_SUPPORTED = "android.media.browse.SEARCH_SUPPORTED"
    private const val SEEK_MS = 10_000L

    /** How long the session stays as the app's after the last playback bound to it goes. */
    private const val LEAVE_MS = 3_000L

    private val main = Handler(Looper.getMainLooper())

    /** The application's context (the activity's, given as the app starts; the service's in its own process). */
    @Volatile var context: Context? = null
        private set

    /** The tree shown: the app's while it shows one, else the one kept on disk (null: none, or not read yet). */
    private var tree: LibraryNode? = null
    private var treeRead = false

    /** Whether the app shows a library now (`MediaLibraryEffect`): browsers' play requests go to it. */
    private var appLibrary = false

    /** The playbacks bound, in the order they were: the latest one shown (as Nucleus's), the one before it shown
     *  again as it goes. */
    private val bindings = mutableListOf<KompozMediaSession>()

    /** The playback shown now. */
    val binding: KompozMediaSession? get() = bindings.lastOrNull()

    private var session: MediaLibrarySession? = null
    private var adapter: KompozSessionPlayer? = null
    private var own: ExoPlayer? = null
    private var service: KompozPlaybackService? = null

    fun attach(context: Context) {
        this.context = context.applicationContext
    }

    // The app's side (the natives' calls).

    /** The app shows `json`'s tree (kompoz-media-session's android/library.rs's format): kept on disk too. */
    @JvmStatic
    fun setLibrary(json: ByteArray) {
        val context = context ?: return
        val parsed = runCatching { LibraryNode.parse(JSONObject(json.toString(Charsets.UTF_8))) }.getOrNull()
        if (parsed == null) {
            Log.w(TAG, "the media library's tree couldn't be read")
            return
        }
        tree = parsed
        treeRead = true
        appLibrary = true
        KompozArtworkProvider.register(context, parsed)
        store(context, json)
        val s = ensureSession()
        // (the browsers subscribed to a folder are told it changed: they ask for it again)
        parsed.all().filter { it.browsable }.forEach { s.notifyChildrenChanged(it.id, it.children.size, null) }
    }

    /** The app no longer shows a library: the tree kept on disk stays, for browsers while the app isn't there. */
    @JvmStatic
    fun clearLibrary() {
        appLibrary = false
        appLeft()
    }

    /** The items a browser asked to play, as their numbers in the tree shown, sent to the app. */
    @JvmStatic
    external fun nativePlay(
        numbers: IntArray,
        start: Int,
    )

    fun bind(binding: KompozMediaSession) {
        bindings += binding
        adapter?.clear()
        ensureSession()
    }

    fun unbind(binding: KompozMediaSession) {
        val shown = this.binding === binding
        if (!bindings.remove(binding)) return
        if (shown) {
            val before = this.binding?.shown
            if (before != null) adapter?.show(before) else adapter?.clear()
        }
        // (a moment later: a playback that leaves the screen as it scrolls, bound again as it comes back, keeps the
        // session and its player rather than release them and make them anew each time, on the UI thread)
        main.removeCallbacks(leftLater)
        main.postDelayed(leftLater, LEAVE_MS)
    }

    private val leftLater = Runnable { appLeft() }

    /** A bound playback's state changed: shown if it is the one shown, and the service started as it starts playing
     *  (its notification). */
    fun show(
        binding: KompozMediaSession,
        state: KompozSessionPlayer.Shown,
    ) {
        binding.shown = state
        if (this.binding !== binding) return
        adapter?.show(state)
        if (state.playing) startService()
    }

    private fun appThere() = appLibrary || bindings.isNotEmpty()

    /** The session, made if there is none, its player the one the app's presence asks for. */
    fun ensureSession(): MediaLibrarySession {
        val context = checkNotNull(context) { "no context" }
        val player =
            if (appThere()) {
                adapter ?: KompozSessionPlayer(::playRequested, SEEK_MS).also { adapter = it }
            } else {
                own ?: ownPlayer(context).also { own = it }
            }
        session?.let { s ->
            if (s.player !== player) {
                s.player = player
                if (player !== own) releaseOwn()
            }
            return s
        }
        val launch =
            context.packageManager.getLaunchIntentForPackage(context.packageName)?.let {
                PendingIntent.getActivity(context, 0, it, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            }
        val made =
            MediaLibrarySession
                .Builder(context, player, Callback)
                .setId(SESSION_ID)
                .apply { launch?.let(::setSessionActivity) }
                .build()
        session = made
        service?.addSession(made)
        return made
    }

    /** The app is gone (no binding, no library): the service's player takes over while a browser holds the
     *  service, else the session goes. */
    private fun appLeft() {
        if (appThere()) return
        val s = session ?: return
        if (service != null) {
            ensureSession()
            service?.stopWhenIdle()
        } else {
            release(s)
        }
    }

    private fun release(s: MediaLibrarySession) {
        service?.removeSession(s)
        s.release()
        session = null
        adapter?.release()
        adapter = null
        releaseOwn()
    }

    private fun releaseOwn() {
        own?.release()
        own = null
    }

    private fun startService() {
        val context = context ?: return
        if (service != null) return
        // (the app is on the screen as it starts playing; refused in the background, where the session's controls
        // still work without the notification)
        runCatching { context.startService(Intent(context, KompozPlaybackService::class.java)) }
            .onFailure { Log.w(TAG, "the media playback service couldn't start: $it") }
    }

    /** The service's player: the library's items, with the audio focus and "becoming noisy" (a headset unplugged)
     *  handled as a music player does. */
    private fun ownPlayer(context: Context): ExoPlayer =
        ExoPlayer
            .Builder(context)
            .setAudioAttributes(
                AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MUSIC).build(),
                true,
            ).setHandleAudioBecomingNoisy(true)
            .setSeekBackIncrementMs(SEEK_MS)
            .setSeekForwardIncrementMs(SEEK_MS)
            .build()

    // The service's side.

    fun serviceCreated(service: KompozPlaybackService) {
        this.service = service
        if (context == null) context = service.applicationContext
        session?.let(service::addSession)
    }

    fun serviceDestroyed(service: KompozPlaybackService) {
        if (this.service !== service) return
        this.service = null
        val s = session ?: return
        if (appThere()) service.removeSession(s) else release(s)
    }

    /** What a controller connecting to the service gets. */
    fun sessionForService(): MediaLibrarySession = ensureSession()

    /** Whether a player plays now (the service stays while one does). */
    fun playing(): Boolean = session?.player?.isPlaying == true

    // The tree.

    private fun libraryFile(context: Context) = File(context.filesDir, "kompoz-media/library.json")

    /** The tree kept on disk (any thread: nothing of this object's state is touched). */
    fun stored(context: Context): LibraryNode? =
        runCatching { LibraryNode.parse(JSONObject(libraryFile(context).readText())) }.getOrNull()

    private fun recentFile(context: Context) = File(context.filesDir, "kompoz-media/recent")

    private fun store(
        context: Context,
        json: ByteArray,
    ) {
        val file = libraryFile(context)
        runCatching {
            file.parentFile?.mkdirs()
            val temporary = File(file.path + ".new")
            temporary.writeBytes(json)
            check(temporary.renameTo(file))
        }.onFailure { Log.w(TAG, "the media library couldn't be kept: $it") }
    }

    /** The tree shown, read from disk the first time it is needed without the app's. */
    fun tree(): LibraryNode? {
        if (!treeRead) {
            treeRead = true
            val context = context ?: return null
            tree = stored(context)?.also { KompozArtworkProvider.register(context, it) }
        }
        return tree
    }

    /** Forgets the tree in memory (a check's: the next browser reads the one on disk, as in a process of its own). */
    fun forget() {
        if (!appLibrary) {
            tree = null
            treeRead = false
        }
    }

    private fun recent(): LibraryNode? {
        val context = context ?: return null
        val id = runCatching { recentFile(context).readText() }.getOrNull() ?: return null
        return tree()?.find(id)?.takeIf { it.playable }
    }

    private fun played(id: String) {
        val context = context ?: return
        runCatching {
            recentFile(context).apply { parentFile?.mkdirs() }.writeText(id)
        }
    }

    // What the app is asked to play (KompozSessionPlayer's setMediaItems: items the callback below resolved).

    private fun playRequested(
        items: List<MediaItem>,
        start: Int,
    ): MediaItem? {
        val tree = tree
        if (!appLibrary || tree == null) return null
        val numbers = mutableListOf<Int>()
        var startNumber = 0
        items.forEachIndexed { n, item ->
            val number = tree.numberOf(item.mediaId) ?: return@forEachIndexed
            if (n == start) startNumber = numbers.size
            numbers += number
        }
        if (numbers.isEmpty()) return null
        nativePlay(numbers.toIntArray(), startNumber)
        return items.getOrNull(start)
    }

    /** Media3's library callbacks: the tree browsed, searched and played. */
    private object Callback : MediaLibrarySession.Callback {
        override fun onGetLibraryRoot(
            session: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            params: LibraryParams?,
        ): ListenableFuture<LibraryResult<MediaItem>> {
            val context = context ?: return Futures.immediateFuture(LibraryResult.ofError(SessionError.ERROR_UNKNOWN))
            if (params?.isRecent == true) {
                // (the system's playback resumption: a root of the item played last, when there is one)
                if (recent() == null) {
                    return Futures.immediateFuture(LibraryResult.ofError(SessionError.ERROR_NOT_SUPPORTED))
                }
                val root =
                    MediaItem
                        .Builder()
                        .setMediaId(RECENT_ROOT)
                        .setMediaMetadata(MediaMetadata.Builder().setIsBrowsable(true).setIsPlayable(false).build())
                        .build()
                return Futures.immediateFuture(LibraryResult.ofItem(root, params))
            }
            val tree = tree()
            val label = context.packageManager.getApplicationLabel(context.applicationInfo).toString()
            val root = tree?.toMediaItem(context, withUri = false) ?: LibraryNode.empty(EMPTY_ROOT, label).toMediaItem(context, false)
            val extras = Bundle()
            extras.putBoolean(SEARCH_SUPPORTED, true)
            tree?.browsableStyle?.let { extras.putInt(MediaConstants.EXTRAS_KEY_CONTENT_STYLE_BROWSABLE, it) }
            tree?.playableStyle?.let { extras.putInt(MediaConstants.EXTRAS_KEY_CONTENT_STYLE_PLAYABLE, it) }
            val result = LibraryParams.Builder().setExtras(extras).build()
            return Futures.immediateFuture(LibraryResult.ofItem(root, result))
        }

        override fun onGetItem(
            session: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            mediaId: String,
        ): ListenableFuture<LibraryResult<MediaItem>> {
            val context = context
            val node = tree()?.find(mediaId)
            return Futures.immediateFuture(
                if (node == null || context == null) {
                    LibraryResult.ofError(SessionError.ERROR_BAD_VALUE)
                } else {
                    LibraryResult.ofItem(node.toMediaItem(context, withUri = false), null)
                },
            )
        }

        override fun onGetChildren(
            session: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            parentId: String,
            page: Int,
            pageSize: Int,
            params: LibraryParams?,
        ): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> {
            val context = context ?: return Futures.immediateFuture(LibraryResult.ofError(SessionError.ERROR_UNKNOWN))
            val children =
                when (parentId) {
                    RECENT_ROOT -> listOfNotNull(recent())
                    EMPTY_ROOT -> emptyList()
                    else ->
                        tree()?.find(parentId)?.children
                            ?: return Futures.immediateFuture(LibraryResult.ofError(SessionError.ERROR_BAD_VALUE))
                }
            return Futures.immediateFuture(LibraryResult.ofItemList(page(children, page, pageSize, context), params))
        }

        override fun onSearch(
            session: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            query: String,
            params: LibraryParams?,
        ): ListenableFuture<LibraryResult<Void>> {
            val found = tree()?.search(query).orEmpty()
            session.notifySearchResultChanged(browser, query, found.size, params)
            return Futures.immediateFuture(LibraryResult.ofVoid())
        }

        override fun onGetSearchResult(
            session: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            query: String,
            page: Int,
            pageSize: Int,
            params: LibraryParams?,
        ): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> {
            val context = context ?: return Futures.immediateFuture(LibraryResult.ofError(SessionError.ERROR_UNKNOWN))
            val found = tree()?.search(query).orEmpty()
            return Futures.immediateFuture(LibraryResult.ofItemList(page(found, page, pageSize, context), params))
        }

        private fun page(
            items: List<LibraryNode>,
            page: Int,
            pageSize: Int,
            context: Context,
        ): ImmutableList<MediaItem> {
            val from = (page.toLong() * pageSize).coerceIn(0, items.size.toLong()).toInt()
            val to = (from.toLong() + pageSize).coerceIn(from.toLong(), items.size.toLong()).toInt()
            return ImmutableList.copyOf(items.subList(from, to).map { it.toMediaItem(context, withUri = false) })
        }

        /** The library's items a controller asked for (by id, or a voice search's query), with what plays them;
         *  anything else left out (the session plays the app's library, nothing a controller brings). */
        override fun onAddMediaItems(
            mediaSession: MediaSession,
            controller: MediaSession.ControllerInfo,
            mediaItems: MutableList<MediaItem>,
        ): ListenableFuture<MutableList<MediaItem>> {
            val context = context ?: return Futures.immediateFuture(mutableListOf())
            return Futures.immediateFuture(
                mediaItems.mapNotNull { resolve(it)?.toMediaItem(context, withUri = true) }.toMutableList(),
            )
        }

        /** One item asked for plays on into its folder's other playable items (Android Auto's way: an album's
         *  track, then the album's next ones). */
        override fun onSetMediaItems(
            mediaSession: MediaSession,
            controller: MediaSession.ControllerInfo,
            mediaItems: MutableList<MediaItem>,
            startIndex: Int,
            startPositionMs: Long,
        ): ListenableFuture<MediaSession.MediaItemsWithStartPosition> {
            val context = context ?: return Futures.immediateFailedFuture(IllegalStateException("no context"))
            val tree = tree()
            val resolved = mediaItems.mapNotNull { resolve(it) }
            if (resolved.isEmpty() || tree == null) {
                return Futures.immediateFailedFuture(IllegalArgumentException("not in the library"))
            }
            val (queue, start) =
                if (resolved.size == 1) {
                    tree.queueOf(resolved[0])
                } else {
                    resolved to startIndex.coerceIn(0, resolved.size - 1)
                }
            queue.getOrNull(start)?.let { played(it.id) }
            return Futures.immediateFuture(
                MediaSession.MediaItemsWithStartPosition(
                    queue.map { it.toMediaItem(context, withUri = true) },
                    start,
                    startPositionMs,
                ),
            )
        }

        /** Play with nothing to play (a headset's play, the system's resumption): the item played last, in its
         *  folder. */
        override fun onPlaybackResumption(
            mediaSession: MediaSession,
            controller: MediaSession.ControllerInfo,
            isForPlayback: Boolean,
        ): ListenableFuture<MediaSession.MediaItemsWithStartPosition> {
            val context = context
            val last = recent()
            val tree = tree()
            if (context == null || last == null || tree == null) {
                return Futures.immediateFailedFuture(UnsupportedOperationException("nothing played yet"))
            }
            val (queue, start) = tree.queueOf(last)
            return Futures.immediateFuture(
                MediaSession.MediaItemsWithStartPosition(
                    queue.map { it.toMediaItem(context, withUri = true) },
                    start,
                    C.TIME_UNSET,
                ),
            )
        }

        private fun resolve(item: MediaItem): LibraryNode? {
            val tree = tree() ?: return null
            tree.find(item.mediaId)?.takeIf { it.playable }?.let { return it }
            val query = item.requestMetadata.searchQuery ?: return null
            return tree.search(query).firstOrNull()
        }
    }
}
