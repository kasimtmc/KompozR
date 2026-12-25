package dev.kompozr.media.exoplayer

import android.content.Context
import android.net.Uri
import android.os.Handler
import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.C
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.UnstableApi
import androidx.media3.common.util.Util
import androidx.media3.database.StandaloneDatabaseProvider
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.datasource.ResolvingDataSource
import androidx.media3.datasource.cache.CacheDataSource
import androidx.media3.datasource.cache.NoOpCacheEvictor
import androidx.media3.datasource.cache.SimpleCache
import androidx.media3.exoplayer.offline.DefaultDownloadIndex
import androidx.media3.exoplayer.offline.Download
import androidx.media3.exoplayer.offline.DownloadManager
import androidx.media3.exoplayer.offline.DownloadRequest
import androidx.media3.exoplayer.scheduler.Requirements
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors

/**
 * KompozR's offline downloads on Android (kompoz-media-exoplayer's android/downloads.rs, kompoz-media-engine's
 * `MediaDownloads`; Nucleus's MediaDownloads.android.kt): Media3's [DownloadManager] into a cache of its own that
 * nothing evicts (in the app's files, not its cache: the system never clears it), its index Media3's database — the
 * downloads survive the app's restart. HLS, DASH and Smooth Streaming are downloaded whole (every variant, rendition
 * and segment) by their modules' downloaders (`:kompoz-media-hls`, `-dash`, `-smoothstreaming`, found by Media3's
 * DefaultDownloaderFactory on the classpath); anything else as one file. A player whose URI is stored reads it through
 * that cache ([storedSource]), network or not. (The cache is keyed by URL, as Media3's is: two downloads naming the
 * same segment URLs store them once — the second completes at once with nothing new fetched — and removing one
 * removes them for both.)
 *
 * Beside Nucleus's download and remove, KompozR's pause and resume: Media3's stop reason of a download
 * ([STOP_REASON_PAUSED] keeps what it stored; none goes on from there). A download the app quit during is paused when
 * the app starts again, as on every platform.
 *
 * The list goes to the native side as one `byte[]` of NUL-ended texts, five a download: uri, state (0 queued, 1
 * downloading, 2 paused, 3 completed, 4 failed), bytes stored, bytes in all (-1 unknown), error ("" none). Every
 * call runs on the main thread (the manager's, posted there when it comes from another).
 */
@OptIn(UnstableApi::class)
internal object KompozMediaDownloads {
    /** Media3's stop reason of a download KompozR paused (any non-zero reason stops a download). */
    private const val STOP_REASON_PAUSED = 1
    private const val POLL_MS = 250L
    private const val FOLDER = "kompoz-media-downloads"

    private val main = Handler(Looper.getMainLooper())

    /** The headers of each download, by the origin its requests go to (playlists and segments alike). */
    private val headersByOrigin = ConcurrentHashMap<String, Map<String, String>>()

    /** Downloads refused before Media3 saw them (the format's module isn't in the app): failed, with why. */
    private val refused = LinkedHashMap<String, String>()

    /** Why each failed download failed (the manager's final exception). */
    private val errors = HashMap<String, String>()

    /** Downloads being removed: out of the list and unplayed at once, before Media3's index forgets them. */
    private val removing = KompozDownloadRemovals()

    private var manager: DownloadManager? = null
    private var polling = false

    @Volatile private var database: StandaloneDatabaseProvider? = null
    @Volatile private var cache: SimpleCache? = null

    private fun database(context: Context): StandaloneDatabaseProvider =
        database ?: synchronized(this) { database ?: StandaloneDatabaseProvider(context).also { database = it } }

    /** The downloads' cache (one SimpleCache a folder in a process: the manager's and the players' reads share it). */
    private fun cache(context: Context): SimpleCache = cache ?: synchronized(this) {
        cache ?: SimpleCache(File(context.filesDir, FOLDER), NoOpCacheEvictor(), database(context)).also { cache = it }
    }

    private fun onMain(block: () -> Unit) {
        if (Looper.myLooper() == Looper.getMainLooper()) block() else main.post(block)
    }

    /** The manager (made on the first call: the downloads of earlier runs listed then), or none without a context. */
    private fun manager(): DownloadManager? {
        manager?.let { return it }
        val context = KompozMediaPlayer.appContext() ?: return null
        val database = database(context)
        val index = DefaultDownloadIndex(database)
        // A download the app quit during is paused (the common contract): its stop reason set in the index before the
        // manager reads it, so it never starts by itself. Its headers, kept in its request, apply again.
        runCatching {
            index.getDownloads().use { cursor ->
                while (cursor.moveToNext()) {
                    val d = cursor.download
                    headersOf(d.request.data).takeIf { it.isNotEmpty() }?.let { headersByOrigin[originOf(d.request.id)] = it }
                    val interrupted = d.state == Download.STATE_QUEUED || d.state == Download.STATE_DOWNLOADING
                    if (interrupted && d.stopReason == Download.STOP_REASON_NONE) {
                        index.setStopReason(d.request.id, STOP_REASON_PAUSED)
                    }
                }
            }
        }
        val upstream: DataSource.Factory = ResolvingDataSource.Factory(
            DefaultHttpDataSource.Factory().setAllowCrossProtocolRedirects(true),
        ) { spec -> headersByOrigin[originOf(spec.uri.toString())]?.let(spec::withAdditionalHeaders) ?: spec }
        val made = DownloadManager(context, database, cache(context), upstream, Executors.newFixedThreadPool(2))
        // Any network, local servers too: the app decides when to download.
        made.requirements = Requirements(0)
        // (a DownloadManager starts paused, for its DownloadService to resume: there is no such service here)
        made.resumeDownloads()
        made.addListener(object : DownloadManager.Listener {
            override fun onInitialized(downloadManager: DownloadManager) = publish()

            override fun onDownloadChanged(downloadManager: DownloadManager, download: Download, finalException: Exception?) {
                val id = download.request.id
                if (download.state == Download.STATE_FAILED) {
                    errors[id] = finalException?.let { "${it.javaClass.simpleName}: ${it.message}" }
                        ?: "the download failed (reason ${download.failureReason})"
                } else {
                    errors.remove(id)
                }
                publish()
            }

            override fun onDownloadRemoved(downloadManager: DownloadManager, download: Download) {
                removing.ended(download.request.id)
                publish()
            }
        })
        manager = made
        return made
    }

    /** What is in the index and running now, sent to the native side; polled while a download runs (its bytes). */
    private fun publish() {
        val m = manager ?: return
        val all = LinkedHashMap<String, Download>()
        runCatching {
            m.downloadIndex.getDownloads().use { cursor ->
                while (cursor.moveToNext()) cursor.download.let { all[it.request.id] = it }
            }
        }
        // (the running ones carry fresh progress)
        for (d in m.currentDownloads) all[d.request.id] = d
        val out = ArrayList<String>()
        var running = false
        for ((id, d) in all) {
            if (d.state == Download.STATE_REMOVING || id in removing) continue
            val state = when (d.state) {
                Download.STATE_DOWNLOADING -> STATE_DOWNLOADING
                Download.STATE_STOPPED -> STATE_PAUSED
                Download.STATE_COMPLETED -> STATE_COMPLETED
                Download.STATE_FAILED -> STATE_FAILED
                else -> STATE_QUEUED // queued, restarting
            }
            running = running || state == STATE_DOWNLOADING || state == STATE_QUEUED
            val total = when {
                d.state == Download.STATE_COMPLETED -> d.bytesDownloaded
                d.contentLength > 0 -> d.contentLength
                else -> -1L
            }
            val error = if (state == STATE_FAILED) errors[id] ?: "the download failed (reason ${d.failureReason})" else ""
            out += listOf(id, state.toString(), d.bytesDownloaded.toString(), total.toString(), error)
        }
        for ((id, why) in refused) {
            if (id !in all) out += listOf(id, STATE_FAILED.toString(), "0", "-1", why)
        }
        nativeDownloads(texts(out))
        if (running && !polling) {
            polling = true
            main.postDelayed({
                polling = false
                publish()
            }, POLL_MS)
        }
    }

    // ---- What the native side calls (from any thread) ---------------------------------------------------------------

    /** The manager made and the list sent (the native side's first read of the downloads). */
    @JvmStatic
    fun start() = onMain {
        if (manager() == null) nativeDownloads(ByteArray(0)) else publish()
    }

    /**
     * Downloads [uri] with `headers` (NUL-ended texts, name then value) on its requests: nothing when it is stored,
     * queued or running; a paused or failed one goes on from what it stored.
     */
    @JvmStatic
    fun download(uri: ByteArray, headers: ByteArray) {
        val id = String(uri)
        val fields = String(headers).split('\u0000').dropLast(1)
        val map = LinkedHashMap<String, String>()
        for (i in 0 until fields.size / 2) map[fields[2 * i]] = fields[2 * i + 1]
        onMain {
            val m = manager() ?: return@onMain
            KompozStreamingModules.missing(id)?.let { why ->
                refused[id] = why
                publish()
                return@onMain
            }
            refused.remove(id)
            removing.ended(id)
            when (runCatching { m.downloadIndex.getDownload(id) }.getOrNull()?.state) {
                Download.STATE_COMPLETED, Download.STATE_QUEUED, Download.STATE_DOWNLOADING, Download.STATE_RESTARTING ->
                    return@onMain
                else -> Unit
            }
            if (map.isNotEmpty()) headersByOrigin[originOf(id)] = map
            // (the headers kept in the request: Media3's index has them after a restart)
            m.addDownload(
                DownloadRequest.Builder(id, Uri.parse(id)).setMimeType(mimeTypeOf(id)).setData(headers).build(),
                Download.STOP_REASON_NONE,
            )
            publish()
        }
    }

    /** Stops [uri]'s download, keeping what it stored. */
    @JvmStatic
    fun pause(uri: ByteArray) {
        val id = String(uri)
        onMain {
            val m = manager() ?: return@onMain
            m.setStopReason(id, STOP_REASON_PAUSED)
            publish()
        }
    }

    /** Goes on with [uri]'s paused download (a failed one: requested again, what it stored kept). */
    @JvmStatic
    fun resume(uri: ByteArray) {
        val id = String(uri)
        onMain {
            val m = manager() ?: return@onMain
            val d = runCatching { m.downloadIndex.getDownload(id) }.getOrNull() ?: return@onMain
            if (d.state == Download.STATE_FAILED) {
                m.addDownload(d.request, Download.STOP_REASON_NONE)
            } else {
                m.setStopReason(id, Download.STOP_REASON_NONE)
            }
            publish()
        }
    }

    /** Stops [uri]'s download if it runs and deletes what it stored. */
    @JvmStatic
    fun remove(uri: ByteArray) {
        val id = String(uri)
        onMain {
            val m = manager() ?: return@onMain
            errors.remove(id)
            if (refused.remove(id) == null) {
                removing.started(id)
                m.removeDownload(id)
            }
            publish()
        }
    }

    // ---- What the players read ------------------------------------------------------------------------------------

    /**
     * A source reading [uri]'s stored copy from the downloads' cache (anything missing from [upstream], nothing written
     * back: playback never changes a download), or null when [uri] isn't stored whole. Asked as a player opens (the
     * main thread, or the player's maker): Media3's index read directly while the manager isn't made yet in this
     * process. One being removed is not stored from the moment [remove] ran, though Media3's index still says it is
     * until its own thread gets to it (and its cache keeps the files until the removal deletes them).
     */
    fun storedSource(context: Context, uri: String, upstream: DataSource.Factory): DataSource.Factory? {
        val stored = runCatching {
            val m = manager
            val state = when {
                m != null -> m.downloadIndex.getDownload(uri)?.state
                // (never downloaded anything: no database read for it)
                !File(context.filesDir, FOLDER).isDirectory -> null
                else -> DefaultDownloadIndex(database(context)).getDownload(uri)?.state
            }
            removing.readsStored(uri, state)
        }.getOrDefault(false)
        if (!stored) return null
        return CacheDataSource.Factory()
            .setCache(cache(context))
            .setUpstreamDataSourceFactory(upstream)
            .setCacheWriteDataSinkFactory(null)
    }

    // ---- Helpers ----------------------------------------------------------------------------------------------------

    private const val STATE_QUEUED = 0
    private const val STATE_DOWNLOADING = 1
    private const val STATE_PAUSED = 2
    private const val STATE_COMPLETED = 3
    private const val STATE_FAILED = 4

    /** The MIME type Media3's downloader factory picks a format's downloader by (none: one progressive file). */
    private fun mimeTypeOf(uri: String): String? = when (Util.inferContentTypeForUriAndMimeType(Uri.parse(uri), null)) {
        C.CONTENT_TYPE_HLS -> MimeTypes.APPLICATION_M3U8
        C.CONTENT_TYPE_DASH -> MimeTypes.APPLICATION_MPD
        C.CONTENT_TYPE_SS -> MimeTypes.APPLICATION_SS
        else -> null
    }

    private fun originOf(uri: String): String {
        val u = Uri.parse(uri)
        return "${u.scheme}://${u.encodedAuthority}"
    }

    private fun headersOf(data: ByteArray): Map<String, String> {
        val fields = String(data).split('\u0000').dropLast(1)
        val map = LinkedHashMap<String, String>()
        for (i in 0 until fields.size / 2) map[fields[2 * i]] = fields[2 * i + 1]
        return map
    }

    private fun texts(list: List<String>): ByteArray {
        val out = StringBuilder()
        for (t in list) out.append(t.replace('\u0000', ' ')).append('\u0000')
        return out.toString().toByteArray()
    }

    @JvmStatic private external fun nativeDownloads(downloads: ByteArray)
}

/**
 * The downloads being removed (any thread reads them: a player opens on its maker): from [KompozMediaDownloads.remove]
 * until Media3's [DownloadManager] has removed them. Media3 removes on a thread of its own — the index says
 * [Download.STATE_COMPLETED] until that thread marks it removing, the cache keeps the files until the removal task
 * deletes them — so a player opened right after a removal, asking the index only, could still read the stored copy
 * (offline, a removed Smooth Streaming download played: CI run 51725066683). Asked here first, it never does.
 */
internal class KompozDownloadRemovals {
    private val ids: MutableSet<String> = ConcurrentHashMap.newKeySet()

    /** [id]'s removal asked for. */
    fun started(id: String) {
        ids += id
    }

    /** [id]'s removal done (Media3's index forgot it), or [id] downloaded again. */
    fun ended(id: String) {
        ids -= id
    }

    operator fun contains(id: String): Boolean = id in ids

    /** Whether a player reads [id] from the downloads' cache: stored whole by Media3's index ([indexState], null when
     *  the index has no such download), and not being removed. */
    fun readsStored(id: String, indexState: Int?): Boolean = indexState == Download.STATE_COMPLETED && id !in ids
}

/**
 * Which of Media3's format modules the app has: HLS, DASH and Smooth Streaming are found by reflection
 * (DefaultMediaSourceFactory, DefaultDownloaderFactory), so a module the app's Gradle project leaves out is only
 * noticed when a media of its format opens — then said plainly, naming the Gradle module to include, instead of
 * Media3's "no suitable media source factory".
 */
@OptIn(UnstableApi::class)
internal object KompozStreamingModules {
    private val present = ConcurrentHashMap<String, Boolean>()

    private fun has(className: String): Boolean = present.getOrPut(className) {
        runCatching { Class.forName(className) }.isSuccess
    }

    /** Why [uri] can't be played or downloaded here (its format's module is missing), null when it can. */
    fun missing(uri: String): String? {
        val (format, module, className) = when (Util.inferContentTypeForUriAndMimeType(Uri.parse(uri), null)) {
            C.CONTENT_TYPE_HLS -> Triple("HLS", ":kompoz-media-hls", "androidx.media3.exoplayer.hls.HlsMediaSource\$Factory")
            C.CONTENT_TYPE_DASH -> Triple("MPEG-DASH", ":kompoz-media-dash", "androidx.media3.exoplayer.dash.DashMediaSource\$Factory")
            C.CONTENT_TYPE_SS -> Triple(
                "Smooth Streaming",
                ":kompoz-media-smoothstreaming",
                "androidx.media3.exoplayer.smoothstreaming.SsMediaSource\$Factory",
            )
            else -> return null
        }
        return if (has(className)) {
            null
        } else {
            "$format needs KompozR's $module module, which the app's Android project doesn't include " +
                "(its settings.gradle.kts and app dependencies)"
        }
    }
}
