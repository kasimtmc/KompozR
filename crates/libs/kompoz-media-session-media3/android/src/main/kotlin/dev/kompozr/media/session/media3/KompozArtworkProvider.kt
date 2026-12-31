package dev.kompozr.media.session.media3

import android.content.ContentProvider
import android.content.ContentResolver
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import dev.kompozr.KompozRuntime
import java.io.File
import java.io.FileNotFoundException
import java.security.MessageDigest
import java.util.concurrent.ConcurrentHashMap

/**
 * The media library's and the session's artwork for other apps (Android Auto, the system's media controls, Wear
 * OS): they can't read the app's files or fetch its URLs, so each artwork is handed to them as a `content:` URI of
 * this provider (`content://<application id>.kompozr.artwork/art/<key>`), read for them here — a file of the app's
 * as it is, a URL downloaded once into the app's cache through the core HTTP layer (the app's library's
 * `nativeDownload`: Cronet's HttpEngine or HttpURLConnection, KompozR's redirect rules, plain HTTP allowed as a
 * media's URL is).
 *
 * Exported read-only, as Android's media apps' artwork providers are (a browser in another app reads it without a
 * grant), and serving only what the app made artwork: each URI's key (a SHA-256 of it) registered as the library or
 * the session shows it; any other key, or a mode other than "r", is refused. Declared by `:kompoz-media-session`'s
 * manifest.
 */
class KompozArtworkProvider : ContentProvider() {
    override fun onCreate(): Boolean = true

    override fun openFile(
        uri: Uri,
        mode: String,
    ): ParcelFileDescriptor {
        if (mode != "r") throw SecurityException("read only")
        val context = context ?: throw FileNotFoundException(uri.toString())
        val key = uri.lastPathSegment ?: throw FileNotFoundException(uri.toString())
        // (in a process the system started for a browser, the registered ones are the library's on disk; read here,
        // on the binder's thread, without the library's state, which is the main thread's)
        if (!registered.containsKey(key)) KompozMediaLibrary.stored(context)?.let { register(context, it) }
        val original = registered[key] ?: throw FileNotFoundException(uri.toString())
        val parsed = Uri.parse(original)
        return when (parsed.scheme) {
            "http", "https" -> ParcelFileDescriptor.open(download(context, key, original), ParcelFileDescriptor.MODE_READ_ONLY)
            ContentResolver.SCHEME_CONTENT, ContentResolver.SCHEME_ANDROID_RESOURCE ->
                context.contentResolver.openFileDescriptor(parsed, "r") ?: throw FileNotFoundException(original)
            ContentResolver.SCHEME_FILE ->
                ParcelFileDescriptor.open(File(parsed.path ?: ""), ParcelFileDescriptor.MODE_READ_ONLY)
            else -> ParcelFileDescriptor.open(File(original), ParcelFileDescriptor.MODE_READ_ONLY)
        }
    }

    /** A URL's picture in the cache, downloaded the first time (a temporary file renamed once whole). */
    private fun download(
        context: Context,
        key: String,
        url: String,
    ): File {
        val file = File(context.cacheDir, "kompoz-artwork/$key")
        if (file.isFile) return file
        file.parentFile?.mkdirs()
        val temporary = File(file.path + ".part")
        // (the app's library, loaded here if the system started the process for a browser)
        KompozRuntime.ensureStarted(context)
        val failed =
            try {
                nativeDownload(url, temporary.path)
            } catch (e: UnsatisfiedLinkError) {
                "$url: the app's library has no media session ($e)"
            }
        failed?.let { why ->
            temporary.delete()
            throw FileNotFoundException(why)
        }
        if (!temporary.renameTo(file)) throw FileNotFoundException(url)
        return file
    }

    override fun getType(uri: Uri): String? = null

    override fun query(
        uri: Uri,
        projection: Array<out String>?,
        selection: String?,
        selectionArgs: Array<out String>?,
        sortOrder: String?,
    ): Cursor? = null

    override fun insert(
        uri: Uri,
        values: ContentValues?,
    ): Uri? = null

    override fun delete(
        uri: Uri,
        selection: String?,
        selectionArgs: Array<out String>?,
    ): Int = 0

    override fun update(
        uri: Uri,
        values: ContentValues?,
        selection: String?,
        selectionArgs: Array<out String>?,
    ): Int = 0

    companion object {
        /** Key -> the artwork's URI as the app gave it. */
        private val registered = ConcurrentHashMap<String, String>()

        private fun authority(context: Context) = "${context.packageName}.kompozr.artwork"

        private fun keyOf(original: String): String =
            MessageDigest
                .getInstance("SHA-256")
                .digest(original.toByteArray(Charsets.UTF_8))
                .joinToString("") { "%02x".format(it) }

        /** `original` as other apps read it: an `android.resource:` URI as it is (any app reads those), anything
         *  else through this provider, registered. */
        fun uriOf(
            context: Context,
            original: String,
        ): Uri {
            if (original.startsWith(ContentResolver.SCHEME_ANDROID_RESOURCE + ":")) return Uri.parse(original)
            val key = keyOf(original)
            registered[key] = original
            return Uri
                .Builder()
                .scheme(ContentResolver.SCHEME_CONTENT)
                .authority(authority(context))
                .appendPath("art")
                .appendPath(key)
                .build()
        }

        /** `url`'s body written to the file `path` (blocking): null once it is whole, else why not. */
        @JvmStatic
        private external fun nativeDownload(
            url: String,
            path: String,
        ): String?

        /** Every artwork of `tree` registered. */
        internal fun register(
            context: Context,
            tree: LibraryNode,
        ) {
            tree.all().forEach { node -> node.artwork?.let { uriOf(context, it) } }
        }
    }
}
