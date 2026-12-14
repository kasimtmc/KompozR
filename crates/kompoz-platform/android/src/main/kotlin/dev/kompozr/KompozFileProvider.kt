package dev.kompozr

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import java.io.File
import java.io.FileNotFoundException

/**
 * (stage 19) A local file handed to the app that opens it (kompoz-ui's `open_uri_for_result` with a path): Android
 * gives no other app a `file://` URI, so the file goes as a `content://` URI of this provider's, which reads it for
 * the app it was granted to (and only that one: the provider isn't exported, each URI is granted as the intent
 * opening it goes). Read only; its name, size and type as other apps ask.
 *
 * Its authority is the app's id with `.kompozr.files` (the merged manifest's `${applicationId}`).
 */
class KompozFileProvider : ContentProvider() {
    override fun onCreate(): Boolean = true

    override fun getType(uri: Uri): String = typeOf(fileOf(uri))

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
        if (mode != "r") throw SecurityException("read only")
        val file = fileOf(uri)
        if (!file.isFile) throw FileNotFoundException(file.path)
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY)
    }

    override fun query(
        uri: Uri,
        projection: Array<out String>?,
        selection: String?,
        selectionArgs: Array<out String>?,
        sortOrder: String?,
    ): Cursor {
        val file = fileOf(uri)
        val columns = projection ?: arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
        val known = columns.filter { it == OpenableColumns.DISPLAY_NAME || it == OpenableColumns.SIZE }
        val cursor = MatrixCursor(known.toTypedArray(), 1)
        cursor.addRow(known.map { if (it == OpenableColumns.DISPLAY_NAME) file.name else file.length() })
        return cursor
    }

    override fun insert(uri: Uri, values: ContentValues?): Uri? = throw UnsupportedOperationException("read only")

    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<out String>?): Int =
        throw UnsupportedOperationException("read only")

    override fun update(uri: Uri, values: ContentValues?, selection: String?, selectionArgs: Array<out String>?): Int =
        throw UnsupportedOperationException("read only")

    companion object {
        fun authority(context: Context): String = context.packageName + ".kompozr.files"

        /** The URI of the file at `path` (an absolute path). */
        fun uriOf(context: Context, path: File): Uri =
            Uri.Builder().scheme("content").authority(authority(context)).encodedPath(Uri.encode(path.absolutePath, "/")).build()

        /** The file a URI of this provider's is (its path, normalized: no `..` out of it). */
        private fun fileOf(uri: Uri): File = File(uri.path ?: throw FileNotFoundException(uri.toString())).canonicalFile

        /** A file's MIME type from its extension (none known: bytes). */
        fun typeOf(file: File): String =
            MimeTypeMap.getSingleton().getMimeTypeFromExtension(file.extension.lowercase()) ?: "application/octet-stream"
    }
}
