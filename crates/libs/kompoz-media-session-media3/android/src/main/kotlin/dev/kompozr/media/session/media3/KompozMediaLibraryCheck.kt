package dev.kompozr.media.session.media3

import android.content.ComponentName
import android.content.Context
import android.media.MediaMetadata
import android.media.browse.MediaBrowser
import android.media.session.MediaController
import android.media.session.PlaybackState
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.MediaConstants
import androidx.media3.session.SessionToken
import androidx.media3.session.MediaBrowser as Media3Browser

/**
 * The library browsed and played as the system's media browsers do (a check's: the showcase's media check, `cargo
 * xtask android media-check`): a framework [MediaBrowser] — what Android Auto speaks — bound to
 * [KompozPlaybackService] by its component (the service's browser action and its export), the whole tree walked
 * (each folder subscribed to), the artwork read back through [KompozArtworkProvider] (and an unknown one refused); a
 * Media3 browser of the service's token reading the root's children and searching; then an item played by id through
 * the browser's session (its controller's `playFromMediaId`, as Android Auto plays an item), until the session says
 * it plays. Lines of tab-separated fields, UTF-8, when it is done ([result]).
 *
 * `own`: the app's library taken back first, so the service's own player plays the tree kept on disk (a browser in
 * a process the system started for it); paused, then stopped as it plays.
 */
@OptIn(UnstableApi::class)
internal class KompozMediaLibraryCheck private constructor(
    private val context: Context,
    private val own: Boolean,
    private val play: String,
    private val search: String,
) {
    private val main = Handler(Looper.getMainLooper())
    private val lines = mutableListOf<String>()
    private var outstanding = 0
    private lateinit var browser: MediaBrowser
    private var controller: MediaController? = null
    private var finished = false

    /** Where the check is: what a stall's line names. */
    private var step = "connection"

    /**
     * Ends the check when it stalls: [STALL_MS] without a step done (not the whole check's time — a busy emulator's
     * player may take long to start, but each step answers or the check is stuck).
     */
    private val stalled = Runnable { finish("failed\ttimeout\t$step") }

    /** A step done, `next` the one awaited now: the stall's clock starts again. */
    private fun progressed(next: String) {
        step = next
        main.removeCallbacks(stalled)
        main.postDelayed(stalled, STALL_MS)
    }

    private fun start() {
        if (own) KompozMediaLibrary.forget()
        val component = ComponentName(context, KompozPlaybackService::class.java)
        browser =
            MediaBrowser(
                context,
                component,
                object : MediaBrowser.ConnectionCallback() {
                    override fun onConnected() = connected()

                    override fun onConnectionFailed() = finish("failed\tconnection")

                    override fun onConnectionSuspended() = finish("failed\tsuspended")
                },
                null,
            )
        browser.connect()
        main.postDelayed(stalled, STALL_MS)
    }

    private fun connected() {
        progressed("children of ${browser.root}")
        val extras = browser.extras ?: Bundle()
        lines +=
            listOf(
                "root",
                browser.root,
                extras.getInt(MediaConstants.EXTRAS_KEY_CONTENT_STYLE_BROWSABLE, 0),
                extras.getInt(MediaConstants.EXTRAS_KEY_CONTENT_STYLE_PLAYABLE, 0),
                extras.getBoolean("android.media.browse.SEARCH_SUPPORTED", false),
            ).joinToString("\t")
        walk(browser.root)
    }

    private fun walk(parent: String) {
        outstanding++
        browser.subscribe(
            parent,
            object : MediaBrowser.SubscriptionCallback() {
                override fun onChildrenLoaded(
                    parentId: String,
                    children: MutableList<MediaBrowser.MediaItem>,
                ) {
                    browser.unsubscribe(parentId)
                    progressed("children")
                    for (child in children) {
                        val d = child.description
                        lines +=
                            listOf(
                                "item",
                                parentId,
                                child.mediaId,
                                child.flags,
                                d.title,
                                d.subtitle ?: "",
                                d.iconUri?.scheme ?: "",
                                d.extras?.getInt(MediaConstants.EXTRAS_KEY_CONTENT_STYLE_PLAYABLE, 0) ?: 0,
                                d.extras?.getString(MediaConstants.EXTRAS_KEY_CONTENT_STYLE_GROUP_TITLE) ?: "",
                            ).joinToString("\t")
                        d.iconUri?.let(::readArtwork)
                        if (child.isBrowsable) walk(child.mediaId!!)
                    }
                    if (--outstanding == 0) media3()
                }

                override fun onError(parentId: String) = finish("failed\tchildren of $parentId")
            },
        )
    }

    private var artworkRead = false

    /** The first artwork read as another app would (its size), and a key the app didn't register refused. */
    private fun readArtwork(uri: Uri) {
        if (artworkRead || uri.scheme != "content") return
        artworkRead = true
        val size = runCatching { context.contentResolver.openInputStream(uri)?.use { it.readBytes().size } }.getOrNull()
        val unknown = uri.buildUpon().path("art/0000").build()
        val refused = runCatching { context.contentResolver.openInputStream(unknown)?.close() }.isFailure
        lines += "art\t${size ?: -1}\t$refused"
    }

    /** Media3's own browser (Android Automotive's, Wear OS's): the root and its children. */
    private fun media3() {
        progressed("media3 browser")
        val token = SessionToken(context, ComponentName(context, KompozPlaybackService::class.java))
        val future = Media3Browser.Builder(context, token).buildAsync()
        future.addListener({
            val b = runCatching { future.get() }.getOrNull() ?: return@addListener finish("failed\tmedia3 browser")
            progressed("media3 root")
            val root = b.getLibraryRoot(null)
            root.addListener({
                val rootId = runCatching { root.get().value?.mediaId }.getOrNull()
                if (rootId == null) {
                    b.release()
                    return@addListener finish("failed\tmedia3 root")
                }
                progressed("media3 children")
                val children = b.getChildren(rootId, 0, PAGE, null)
                children.addListener({
                    val ids = runCatching { children.get().value?.map { it.mediaId } }.getOrNull().orEmpty()
                    lines += "media3\t$rootId\t" + ids.joinToString(",")
                    searched(b)
                }, context.mainExecutor)
            }, context.mainExecutor)
        }, context.mainExecutor)
    }

    /** A search, as Android Auto's search box and voice ask (Media3's browser: the framework's has none). */
    private fun searched(b: Media3Browser) {
        progressed("search")
        val asked = b.search(search, null)
        asked.addListener({
            val found = b.getSearchResult(search, 0, PAGE, null)
            found.addListener({
                val ids = runCatching { found.get().value?.map { it.mediaId } }.getOrNull().orEmpty()
                lines += "search\t" + ids.joinToString(",")
                b.release()
                played()
            }, context.mainExecutor)
        }, context.mainExecutor)
    }

    /** `play` played through the browser's session, as Android Auto plays an item. */
    private fun played() {
        progressed("playing")
        val c = MediaController(context, browser.sessionToken)
        controller = c
        c.registerCallback(
            object : MediaController.Callback() {
                override fun onPlaybackStateChanged(state: PlaybackState?) = check(c)

                override fun onMetadataChanged(metadata: MediaMetadata?) = check(c)
            },
            main,
        )
        c.transportControls.playFromMediaId(play, null)
    }

    private var stage = 0

    private fun check(c: MediaController) {
        val state = c.playbackState?.state
        val title = c.metadata?.getString(MediaMetadata.METADATA_KEY_TITLE)
        when {
            stage == 0 && state == PlaybackState.STATE_PLAYING && title != null -> {
                stage = 1
                lines += "playing\t$title\t${c.queue?.size ?: 0}"
                progressed("paused")
                if (!own) return finish(null)
                c.transportControls.pause()
            }
            stage == 1 && state == PlaybackState.STATE_PAUSED -> {
                stage = 2
                lines += "paused\t$title"
                progressed("stopped")
                c.transportControls.stop()
            }
            stage == 2 && (state == PlaybackState.STATE_STOPPED || state == PlaybackState.STATE_NONE) -> {
                lines += "stopped"
                finish(null)
            }
        }
    }

    private fun finish(line: String?) {
        if (finished) return
        finished = true
        line?.let { lines += it }
        main.removeCallbacksAndMessages(null)
        runCatching { browser.disconnect() }
        result = lines.joinToString("\n").toByteArray(Charsets.UTF_8)
        running = null
    }

    companion object {
        /** The longest a step may take (see [stalled]). */
        private const val STALL_MS = 30_000L
        private const val PAGE = 100

        @Volatile private var running: KompozMediaLibraryCheck? = null

        /** The last check's lines, once it is done (null while it runs, or before any). */
        @Volatile private var result: ByteArray? = null

        /** Starts a check (see the class); its lines come from [result]. */
        @JvmStatic
        fun start(
            own: Boolean,
            play: ByteArray,
            search: ByteArray,
        ) {
            val context = KompozMediaLibrary.context ?: return
            result = null
            val check = KompozMediaLibraryCheck(context, own, play.toString(Charsets.UTF_8), search.toString(Charsets.UTF_8))
            running = check
            check.start()
        }

        @JvmStatic
        fun result(): ByteArray? = result
    }
}
