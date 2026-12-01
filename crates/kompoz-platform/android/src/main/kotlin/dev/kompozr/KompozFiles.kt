package dev.kompozr

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.util.Log
import android.webkit.MimeTypeMap
import java.lang.ref.WeakReference
import java.util.Locale

/**
 * The system's file dialogs for KompozR's FileKit launchers (kompoz-filekit; C++'s KompozFiles.java), and the
 * `content://` files they give read and written for native code. A dialog is shown from this activity (transparent,
 * declared in this library's manifest): it starts the system's document picker (the photo picker for images and
 * videos on Android 13+), hands what was chosen to native code and finishes — the app's activity is singleTask, and
 * a picker's result comes back to the activity that asked, this one, whatever the app's activity does meanwhile.
 *
 * Texts cross JNI as UTF-8 byte arrays (a path or URI may hold what modified UTF-8 can't carry), lists of them as
 * one array, each ended by a NUL.
 */
class KompozFiles : Activity() {
    private var request = 0L
    private var answered = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        request = intent.getLongExtra("request", 0)
        if (savedInstanceState != null) return // (made again while the picker is shown: its result comes here)
        val picker = pickerIntent(intent)
        try {
            @Suppress("DEPRECATION")
            startActivityForResult(picker, 1)
        } catch (e: ActivityNotFoundException) {
            answer(null, "kompoz: no app here picks files (${picker.action})")
        }
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        @Suppress("DEPRECATION")
        super.onActivityResult(requestCode, resultCode, data)
        val uris = ArrayList<String>()
        // (what the picker gave access to: a tree's own URI for a folder, under which its documents are reached)
        val granted = ArrayList<Uri>()
        if (resultCode == RESULT_OK && data != null) {
            val clip = data.clipData
            if (clip != null) {
                for (i in 0 until clip.itemCount) clip.getItemAt(i).uri?.let {
                    uris.add(it.toString())
                    granted.add(it)
                }
            } else {
                data.data?.let { picked ->
                    var uri = picked
                    if (intent.getIntExtra("kind", OPEN_FILES) == OPEN_DIRECTORY) {
                        // A tree: as its root folder's document (its children are reached through it).
                        uri = DocumentsContract.buildDocumentUriUsingTree(uri, DocumentsContract.getTreeDocumentId(uri))
                    }
                    uris.add(uri.toString())
                    granted.add(picked)
                }
            }
        }
        // The access the picker gave is this activity's, and goes with it: given to the app itself (its other
        // activities, its native code's threads) until the app ends, as the picker gave it — a tree's with its prefix
        // (every document under it: the folder's listing `…/children`, what is made in it, not only the folder's own
        // URI), persistable where the picker allows it (bookmarkData keeps it then).
        val flags = (data?.flags ?: 0) and (Intent.FLAG_GRANT_READ_URI_PERMISSION or
            Intent.FLAG_GRANT_WRITE_URI_PERMISSION or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION or
            Intent.FLAG_GRANT_PREFIX_URI_PERMISSION)
        for (u in granted) {
            try {
                if (flags != 0) grantUriPermission(packageName, u, flags)
            } catch (e: SecurityException) {
                Log.w("kompoz", "can't keep the access to $u: $e")
            }
        }
        answer(uris, null)
    }

    private fun answer(uris: List<String>?, error: String?) {
        if (!answered) {
            answered = true
            nativeOnResult(request, uris?.let(::joined), error?.toByteArray())
        }
        finish()
        @Suppress("DEPRECATION")
        overridePendingTransition(0, 0)
    }

    override fun onDestroy() {
        if (!answered && isFinishing) { // (gone without a result: closed)
            answered = true
            nativeOnResult(request, ByteArray(0), null)
        }
        super.onDestroy()
    }

    companion object {
        /** The app's context (the application's, set as KompozActivity is created): what files are reached with. */
        @Volatile
        @JvmStatic
        var context: Context? = null

        /** The app's activity, where a dialog is started from. */
        @JvmStatic
        var activity: WeakReference<Activity> = WeakReference(null)

        // What native code's FileDialogKind and FileKitTypeKind are.
        private const val OPEN_FILES = 0
        private const val OPEN_DIRECTORY = 1
        private const val SAVE_FILE = 2
        private const val TYPE_FILE = 0
        private const val TYPE_IMAGE = 1
        private const val TYPE_VIDEO = 2
        private const val TYPE_IMAGE_AND_VIDEO = 3

        /** What was chosen (each URI NUL-ended; empty: closed without a choice), or why it couldn't be shown. */
        @JvmStatic
        private external fun nativeOnResult(request: Long, uris: ByteArray?, error: ByteArray?)

        private fun text(bytes: ByteArray): String = bytes.toString(Charsets.UTF_8)

        private fun joined(list: List<String>): ByteArray {
            val out = java.io.ByteArrayOutputStream()
            for (s in list) {
                out.write(s.toByteArray())
                out.write(0)
            }
            return out.toByteArray()
        }

        private fun split(bytes: ByteArray): List<String> = text(bytes).split('\u0000').filter { it.isNotEmpty() }

        // ---- Called from native code ------------------------------------------------------------------------------

        /** Shows a dialog over the app's activity: its answer comes to nativeOnResult with `request`. */
        @JvmStatic
        fun show(request: Long, kind: Int, type: Int, extensions: ByteArray, multiple: Boolean, maxItems: Int,
                 suggestedName: ByteArray, initial: ByteArray) {
            val from = activity.get()
            if (from == null) {
                nativeOnResult(request, null, "kompoz: there is no activity to show the file dialog over".toByteArray())
                return
            }
            val intent = Intent(from, KompozFiles::class.java)
                .putExtra("request", request).putExtra("kind", kind).putExtra("type", type)
                .putExtra("extensions", split(extensions).toTypedArray()).putExtra("multiple", multiple)
                .putExtra("maxItems", maxItems).putExtra("name", text(suggestedName)).putExtra("initial", text(initial))
            try {
                from.startActivity(intent)
                @Suppress("DEPRECATION")
                from.overridePendingTransition(0, 0)
            } catch (e: ActivityNotFoundException) {
                nativeOnResult(request, null, "kompoz: dev.kompozr.KompozFiles isn't in the app's manifest".toByteArray())
            }
        }

        private fun pickerIntent(input: Intent): Intent {
            val kind = input.getIntExtra("kind", OPEN_FILES)
            val type = input.getIntExtra("type", TYPE_FILE)
            val multiple = input.getBooleanExtra("multiple", false)
            val maxItems = input.getIntExtra("maxItems", 0)
            val initial = input.getStringExtra("initial") ?: ""
            val intent: Intent
            if (kind == OPEN_DIRECTORY) {
                intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE)
            } else if (kind == SAVE_FILE) {
                val name = input.getStringExtra("name") ?: ""
                intent = Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                    .setType(mimeOfName(name)).putExtra(Intent.EXTRA_TITLE, name)
            } else if (type != TYPE_FILE && Build.VERSION.SDK_INT >= 33) {
                // The photo picker (Android 13+): no permission needed, the user's photos and videos.
                intent = Intent(MediaStore.ACTION_PICK_IMAGES)
                if (type == TYPE_IMAGE) intent.type = "image/*" else if (type == TYPE_VIDEO) intent.type = "video/*"
                if (multiple) {
                    val most = MediaStore.getPickImagesMaxLimit()
                    intent.putExtra(MediaStore.EXTRA_PICK_IMAGES_MAX, if (maxItems > 1) minOf(maxItems, most) else most)
                }
                return intent
            } else {
                intent = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                val types = mimeTypes(type, input.getStringArrayExtra("extensions"))
                intent.type = if (types.size == 1) types[0] else "*/*"
                if (types.size > 1) intent.putExtra(Intent.EXTRA_MIME_TYPES, types)
                if (multiple) intent.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
            }
            if (initial.startsWith("content://")) intent.putExtra(DocumentsContract.EXTRA_INITIAL_URI, Uri.parse(initial))
            return intent
        }

        /** The MIME types of the extensions asked for (any file where one has none known). */
        private fun mimeTypes(type: Int, extensions: Array<String>?): Array<String> {
            if (type == TYPE_IMAGE) return arrayOf("image/*")
            if (type == TYPE_VIDEO) return arrayOf("video/*")
            if (type == TYPE_IMAGE_AND_VIDEO) return arrayOf("image/*", "video/*")
            if (extensions.isNullOrEmpty()) return arrayOf("*/*")
            val out = ArrayList<String>()
            for (e in extensions) {
                var mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(e.lowercase(Locale.ROOT))
                if (mime == null) {
                    // (markdown and others Android doesn't know: as text, else anything)
                    mime = if (e.equals("md", true) || e.equals("markdown", true)) "text/markdown" else return arrayOf("*/*")
                }
                if (mime !in out) out.add(mime)
                if (mime.startsWith("text/") && "text/plain" !in out) out.add("text/plain") // (some providers say so)
            }
            return out.toTypedArray()
        }

        private fun mimeOfName(name: String): String {
            val dot = name.lastIndexOf('.')
            val mime = if (dot >= 0) MimeTypeMap.getSingleton().getMimeTypeFromExtension(name.substring(dot + 1).lowercase(Locale.ROOT)) else null
            return mime ?: "application/octet-stream"
        }

        // ---- content:// files, for native code (any thread: its workers attached to the VM) -------------------------

        private fun resolver() = context?.contentResolver

        /** Its bytes, or null. */
        @JvmStatic
        fun read(uri: ByteArray): ByteArray? = try {
            resolver()?.openInputStream(Uri.parse(text(uri)))?.use { it.readBytes() }
        } catch (e: Exception) {
            Log.w("kompoz", "can't read ${text(uri)}: $e")
            null
        }

        /** It written with `bytes` (truncated first where the provider can); whether it was. */
        @JvmStatic
        fun write(uri: ByteArray, bytes: ByteArray): Boolean {
            val u = Uri.parse(text(uri))
            val r = resolver() ?: return false
            return try {
                val out = try {
                    r.openOutputStream(u, "wt")
                } catch (e: IllegalArgumentException) {
                    r.openOutputStream(u, "w") // (providers without truncation)
                } catch (e: UnsupportedOperationException) {
                    r.openOutputStream(u, "w")
                }
                out?.use { it.write(bytes) } != null
            } catch (e: Exception) {
                Log.w("kompoz", "can't write ${text(uri)}: $e")
                false
            }
        }

        /** Its name, size, MIME type, last change (ms) and "d" if a folder, each NUL-ended; null if it isn't there. */
        @JvmStatic
        fun query(uri: ByteArray): ByteArray? {
            val c = context ?: return null
            val u = Uri.parse(text(uri))
            val document = DocumentsContract.isDocumentUri(c, u)
            val columns = if (document) {
                arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME, DocumentsContract.Document.COLUMN_SIZE,
                        DocumentsContract.Document.COLUMN_MIME_TYPE, DocumentsContract.Document.COLUMN_LAST_MODIFIED)
            } else {
                arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
            }
            return try {
                c.contentResolver.query(u, columns, null, null, null)?.use { cursor ->
                    if (!cursor.moveToFirst()) return null
                    val name = if (cursor.isNull(0)) u.lastPathSegment ?: "" else cursor.getString(0)
                    val size = if (cursor.isNull(1)) -1L else cursor.getLong(1)
                    val mime = (if (document) cursor.getString(2) else c.contentResolver.getType(u)) ?: ""
                    val modified = if (document && !cursor.isNull(3)) cursor.getLong(3) else 0L
                    val folder = mime == DocumentsContract.Document.MIME_TYPE_DIR
                    joined(listOf(name, size.toString(), mime, modified.toString(), if (folder) "d" else "-"))
                }
            } catch (e: Exception) {
                null
            }
        }

        /** A picked folder's children: each one's URI and name, NUL-ended, one after the other. */
        @JvmStatic
        fun children(uri: ByteArray): ByteArray {
            val folder = Uri.parse(text(uri))
            val out = ArrayList<String>()
            try {
                val list = DocumentsContract.buildChildDocumentsUriUsingTree(folder, DocumentsContract.getDocumentId(folder))
                val columns = arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID, DocumentsContract.Document.COLUMN_DISPLAY_NAME)
                resolver()?.query(list, columns, null, null, null)?.use { c ->
                    while (c.moveToNext()) {
                        out.add(DocumentsContract.buildDocumentUriUsingTree(folder, c.getString(0)).toString())
                        out.add(c.getString(1))
                    }
                }
            } catch (e: Exception) {
                // (not a folder of a picked tree, or no access to it: none)
                Log.w("kompoz", "can't list ${text(uri)}: $e")
            }
            return joined(out)
        }

        /** A new file (or folder) in a picked folder: its URI, null if it can't be made. */
        @JvmStatic
        fun create(parent: ByteArray, name: ByteArray, directory: Boolean): ByteArray? = try {
            val r = resolver()
            val mime = if (directory) DocumentsContract.Document.MIME_TYPE_DIR else mimeOfName(text(name))
            r?.let { DocumentsContract.createDocument(it, Uri.parse(text(parent)), mime, text(name)) }?.toString()?.toByteArray()
        } catch (e: Exception) {
            Log.w("kompoz", "can't make ${text(name)} in ${text(parent)}: $e")
            null
        }

        @JvmStatic
        fun remove(uri: ByteArray): Boolean = try {
            resolver()?.let { DocumentsContract.deleteDocument(it, Uri.parse(text(uri))) } ?: false
        } catch (e: Exception) {
            false
        }

        /** Its access kept after the app restarts (bookmarkData): read and write where it was given both. */
        @JvmStatic
        fun persist(uri: ByteArray) {
            val r = resolver() ?: return
            val u = Uri.parse(text(uri))
            try {
                r.takePersistableUriPermission(u, Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
            } catch (e: SecurityException) {
                try {
                    r.takePersistableUriPermission(u, Intent.FLAG_GRANT_READ_URI_PERMISSION)
                } catch (ignored: SecurityException) {
                    // (one that can't be kept: a photo picker's)
                }
            }
        }
    }
}
