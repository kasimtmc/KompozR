package dev.kompozr.trash

import android.app.Activity
import android.app.PendingIntent
import android.content.ContentResolver
import android.content.ContentUris
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.content.IntentSender
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.MediaStore
import android.util.Log
import dev.kompozr.KompozRuntime
import java.io.File
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.CountDownLatch
import java.util.concurrent.atomic.AtomicLong

/**
 * The trash for KompozR's kompoz-trash (its Rust `android` module the native side): MediaStore's trash, Android 11's
 * and later (API 30), for media files — what the gallery's "Recently deleted" shows. A file is found by its path in
 * `MediaStore.Files` (`DATA`); the app's own go to the trash, back and away directly (`IS_TRASHED`, a delete),
 * another app's through the system's request (`createTrashRequest`, `createDeleteRequest`: the system asks the user,
 * from [KompozTrashRequest], a transparent activity of this library's).
 *
 * Called from native code on a worker thread, which waits for the user's answer. Texts cross JNI as UTF-8 byte
 * arrays; a list as texts each ended by a NUL: per item its URI, its file's path in the trash, its `DATE_EXPIRES`,
 * its `SIZE`. An answer: `ok`, `cancelled`, `unsupported`, `no trash`/`not found`/`no such item` and a NUL and the
 * path or URI, else what failed.
 */
internal object KompozTrash {
    private const val TAG = "kompoz"

    private fun context(): Context? = KompozRuntime.activity ?: KompozRuntime.applicationContext

    private fun text(bytes: ByteArray): String = bytes.toString(Charsets.UTF_8)

    private fun texts(bytes: ByteArray): List<String> = text(bytes).split('\u0000').dropLast(1)

    private fun answer(word: String, about: String? = null): ByteArray =
        (if (about == null) word else "$word\u0000$about").toByteArray(Charsets.UTF_8)

    private fun supported(): Boolean = Build.VERSION.SDK_INT >= Build.VERSION_CODES.R

    /** A media item's URI in its own collection (what the system's requests take), by its MediaStore type. */
    private fun itemUri(volume: String, id: Long, mediaType: Int): Uri? {
        val collection = when (mediaType) {
            MediaStore.Files.FileColumns.MEDIA_TYPE_IMAGE -> MediaStore.Images.Media.getContentUri(volume)
            MediaStore.Files.FileColumns.MEDIA_TYPE_VIDEO -> MediaStore.Video.Media.getContentUri(volume)
            MediaStore.Files.FileColumns.MEDIA_TYPE_AUDIO -> MediaStore.Audio.Media.getContentUri(volume)
            else -> return null
        }
        return ContentUris.withAppendedId(collection, id)
    }

    /** The media item of a file by its path; none where MediaStore has none (not media, not scanned). */
    private fun mediaUri(resolver: ContentResolver, path: String): Uri? {
        val projection = arrayOf(
            MediaStore.Files.FileColumns._ID,
            MediaStore.Files.FileColumns.MEDIA_TYPE,
            MediaStore.Files.FileColumns.VOLUME_NAME,
        )
        @Suppress("DEPRECATION")
        val selection = "${MediaStore.Files.FileColumns.DATA} = ?"
        resolver.query(MediaStore.Files.getContentUri(MediaStore.VOLUME_EXTERNAL), projection, selection,
            arrayOf(path), null)?.use { c ->
            if (c.moveToFirst()) return itemUri(c.getString(2), c.getLong(0), c.getInt(1))
        }
        return null
    }

    /** Each URI's trash mark set the app's own way; those it may not change (another app's) given back. */
    private fun markTrashed(resolver: ContentResolver, uris: List<Uri>, trashed: Boolean): List<Uri> {
        val others = ArrayList<Uri>()
        val values = ContentValues().apply { put(MediaStore.MediaColumns.IS_TRASHED, if (trashed) 1 else 0) }
        for (uri in uris) {
            try {
                if (resolver.update(uri, values, null, null) == 0) others.add(uri)
            } catch (e: SecurityException) {
                others.add(uri)
            }
        }
        return others
    }

    /** Asks the user through the system's request; `ok` or `cancelled`. */
    private fun ask(context: Context, request: PendingIntent): ByteArray =
        if (KompozTrashRequest.ask(context, request.intentSender)) answer("ok") else answer("cancelled")

    /** The files at `paths` put in MediaStore's trash. */
    @JvmStatic
    fun moveToTrash(paths: ByteArray): ByteArray {
        if (!supported()) return answer("unsupported")
        val context = context() ?: return answer("no app context")
        val resolver = context.contentResolver
        val uris = ArrayList<Uri>()
        for (path in texts(paths)) {
            if (!File(path).exists()) return answer("not found", path)
            uris.add(mediaUri(resolver, path) ?: return answer("no trash", path))
        }
        return try {
            val others = markTrashed(resolver, uris, true)
            if (others.isEmpty()) answer("ok") else ask(context, MediaStore.createTrashRequest(resolver, others, true))
        } catch (e: Exception) {
            Log.w(TAG, "kompoz: the trash: $e")
            answer("$e")
        }
    }

    /** What MediaStore's trash holds (media the app can see: its own, and others' with media permission). */
    @JvmStatic
    fun items(): ByteArray {
        if (!supported()) return ByteArray(0)
        val context = context() ?: return ByteArray(0)
        val projection = arrayOf(
            MediaStore.Files.FileColumns._ID,
            MediaStore.Files.FileColumns.MEDIA_TYPE,
            MediaStore.Files.FileColumns.VOLUME_NAME,
            @Suppress("DEPRECATION") MediaStore.Files.FileColumns.DATA,
            MediaStore.Files.FileColumns.DATE_EXPIRES,
            MediaStore.Files.FileColumns.SIZE,
        )
        val args = Bundle().apply {
            putInt(MediaStore.QUERY_ARG_MATCH_TRASHED, MediaStore.MATCH_ONLY)
        }
        val out = StringBuilder()
        try {
            context.contentResolver.query(MediaStore.Files.getContentUri(MediaStore.VOLUME_EXTERNAL), projection,
                args, null)?.use { c ->
                while (c.moveToNext()) {
                    val uri = itemUri(c.getString(2), c.getLong(0), c.getInt(1)) ?: continue
                    out.append(uri).append('\u0000')
                    out.append(c.getString(3) ?: "").append('\u0000')
                    out.append(if (c.isNull(4)) "" else c.getLong(4).toString()).append('\u0000')
                    out.append(if (c.isNull(5)) "" else c.getLong(5).toString()).append('\u0000')
                }
            }
        } catch (e: Exception) {
            Log.w(TAG, "kompoz: the trash's list: $e")
        }
        return out.toString().toByteArray(Charsets.UTF_8)
    }

    /** Trashed items (their URIs) put back where they were. */
    @JvmStatic
    fun restore(ids: ByteArray): ByteArray {
        if (!supported()) return answer("unsupported")
        val context = context() ?: return answer("no app context")
        val resolver = context.contentResolver
        val uris = texts(ids).map(Uri::parse)
        return try {
            val others = markTrashed(resolver, uris, false)
            if (others.isEmpty()) answer("ok") else ask(context, MediaStore.createTrashRequest(resolver, others, false))
        } catch (e: Exception) {
            answer("$e")
        }
    }

    /** Trashed items (their URIs) deleted for good. */
    @JvmStatic
    fun delete(ids: ByteArray): ByteArray {
        if (!supported()) return answer("unsupported")
        val context = context() ?: return answer("no app context")
        return deleteUris(context, texts(ids).map(Uri::parse))
    }

    private fun deleteUris(context: Context, uris: List<Uri>): ByteArray {
        val resolver = context.contentResolver
        val others = ArrayList<Uri>()
        return try {
            for (uri in uris) {
                try {
                    if (resolver.delete(uri, null, null) == 0) others.add(uri)
                } catch (e: SecurityException) {
                    others.add(uri)
                }
            }
            if (others.isEmpty()) answer("ok") else ask(context, MediaStore.createDeleteRequest(resolver, others))
        } catch (e: Exception) {
            answer("$e")
        }
    }

    /** Everything MediaStore's trash holds (that the app can see) deleted for good. */
    @JvmStatic
    fun empty(): ByteArray {
        if (!supported()) return answer("unsupported")
        val context = context() ?: return answer("no app context")
        val listed = texts(items())
        val uris = listed.chunked(4).filter { it.size == 4 }.map { Uri.parse(it[0]) }
        return if (uris.isEmpty()) answer("ok") else deleteUris(context, uris)
    }
}

/**
 * The system's question about another app's media (MediaStore's trash and delete requests), asked from this
 * transparent activity (declared in this library's manifest): it starts the request's intent sender, hands the
 * user's answer to the worker thread waiting in [ask] and finishes.
 */
class KompozTrashRequest : Activity() {
    private var request = 0L
    private var answered = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        request = intent.getLongExtra("request", 0)
        if (savedInstanceState != null) return // (made again while the question is shown: its result comes here)
        @Suppress("DEPRECATION")
        val sender: IntentSender? = intent.getParcelableExtra("sender")
        if (sender == null) {
            answer(false)
            return
        }
        try {
            @Suppress("DEPRECATION")
            startIntentSenderForResult(sender, 1, null, 0, 0, 0)
        } catch (e: IntentSender.SendIntentException) {
            Log.w("kompoz", "kompoz: the trash's request: $e")
            answer(false)
        }
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        @Suppress("DEPRECATION")
        super.onActivityResult(requestCode, resultCode, data)
        answer(resultCode == RESULT_OK)
    }

    private fun answer(yes: Boolean) {
        if (!answered) {
            answered = true
            done(request, yes)
        }
        finish()
        @Suppress("DEPRECATION")
        overridePendingTransition(0, 0)
    }

    override fun onDestroy() {
        if (!answered && isFinishing) { // (gone without an answer: no)
            answered = true
            done(request, false)
        }
        super.onDestroy()
    }

    companion object {
        private val next = AtomicLong(1)
        private val waiting = ConcurrentHashMap<Long, Pair<CountDownLatch, BooleanArray>>()

        private fun done(request: Long, yes: Boolean) {
            val (latch, answer) = waiting.remove(request) ?: return
            answer[0] = yes
            latch.countDown()
        }

        /** The request's question asked (from the app's activity, or a new task without one); whether the user
         *  said yes. Waits on the calling thread (a worker's, never the main one). */
        fun ask(context: Context, sender: IntentSender): Boolean {
            val id = next.getAndIncrement()
            val latch = CountDownLatch(1)
            val answer = BooleanArray(1)
            waiting[id] = latch to answer
            val intent = Intent(context, KompozTrashRequest::class.java)
                .putExtra("request", id)
                .putExtra("sender", sender)
            if (context !is Activity) intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            try {
                context.startActivity(intent)
            } catch (e: Exception) {
                waiting.remove(id)
                Log.w("kompoz", "kompoz: the trash's request: $e")
                return false
            }
            latch.await()
            return answer[0]
        }
    }
}
